//! Integração com o sistema: efeitos de janela (DWM), ícone da bandeja e
//! leitura de bateria de dispositivos Bluetooth via PnP do Windows.

use crate::model::{BatteryState, Caps, Connection, Controls, Device};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------------------------------------------------------------- DWM

#[cfg(windows)]
mod win {
    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn FindWindowW(class: *const u16, title: *const u16) -> isize;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        pub fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const u32, size: u32) -> i32;
    }
}

/// Cantos arredondados + modo escuro + backdrop translúcido (Windows 11).
#[cfg(windows)]
pub fn apply_window_effects(title: &str) {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe { win::FindWindowW(std::ptr::null(), wide.as_ptr()) };
    if hwnd == 0 {
        return;
    }
    unsafe {
        // DWMWA_USE_IMMERSIVE_DARK_MODE
        let dark: u32 = 1;
        win::DwmSetWindowAttribute(hwnd, 20, &dark, 4);
        // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND
        let round: u32 = 2;
        win::DwmSetWindowAttribute(hwnd, 33, &round, 4);
        // DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW (acrylic)
        let backdrop: u32 = 3;
        win::DwmSetWindowAttribute(hwnd, 38, &backdrop, 4);
        // borda escura
        let border = 0x002A_1E14u32; // ABGR
        win::DwmSetWindowAttribute(hwnd, 34, &border, 4);
    }
}

#[cfg(not(windows))]
pub fn apply_window_effects(_title: &str) {}

// ---------------------------------------------------------------- ícone

/// Desenha o ícone do app/bandeja: anel de bateria com brilho.
/// `size` em pixels, `level` 0..=100 (None = sem leitura).
pub fn battery_icon(level: Option<u8>, charging: bool, size: u32, solid_bg: bool) -> Vec<u8> {
    let n = size as f32;
    let mut px = vec![0u8; (size * size * 4) as usize];
    let (fg, dim) = icon_colors(level, charging);

    let c = n / 2.0;
    let radius = n * 0.36;
    let thickness = (n * 0.105).max(1.6);
    let pct = match level {
        Some(l) => l as f32 / 100.0,
        None => 0.0,
    };

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let dist = (dx * dx + dy * dy).sqrt();
            let mut rgba = [0u8, 0, 0, 0];

            if solid_bg {
                // fundo arredondado
                let half = n / 2.0 - 0.5;
                let r = n * 0.22;
                let qx = (dx.abs() - (half - r)).max(0.0);
                let qy = (dy.abs() - (half - r)).max(0.0);
                let d = (qx * qx + qy * qy).sqrt() - r;
                if d <= 0.0 {
                    rgba = [0x12, 0x17, 0x22, 255];
                }
            }

            if (dist - radius).abs() <= thickness / 2.0 {
                // ângulo começando no topo, sentido horário
                let ang = dy.atan2(dx) + std::f32::consts::FRAC_PI_2;
                let ang = if ang < 0.0 { ang + std::f32::consts::TAU } else { ang };
                let frac = ang / std::f32::consts::TAU;
                let col = if frac <= pct { fg } else { dim };
                rgba = [col.0, col.1, col.2, 255];
            }

            // núcleo suave para dar peso visual
            if dist <= radius - thickness * 0.75 && pct > 0.0 {
                let a = (18.0 * pct) as u8;
                rgba = [fg.0, fg.1, fg.2, a];
            }

            let i = ((y * size + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&rgba);
        }
    }
    px
}

fn icon_colors(level: Option<u8>, charging: bool) -> ((u8, u8, u8), (u8, u8, u8)) {
    if charging {
        return ((0x38, 0xBD, 0xF8), (0x1E, 0x3A, 0x4A));
    }
    match level {
        Some(l) if l <= 15 => ((0xF8, 0x71, 0x71), (0x3A, 0x1E, 0x22)),
        Some(l) if l <= 35 => ((0xFB, 0xBF, 0x24), (0x3A, 0x30, 0x1A)),
        Some(_) => ((0x34, 0xD3, 0x99), (0x16, 0x33, 0x2A)),
        None => ((0x64, 0x6E, 0x84), (0x22, 0x28, 0x34)),
    }
}

// ---------------------------------------------------------------- volume do Windows

#[cfg(windows)]
mod keys {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    }
    pub const VK_VOLUME_DOWN: u8 = 0xAE;
    pub const VK_VOLUME_UP: u8 = 0xAF;
    pub fn tap(vk: u8) {
        unsafe {
            keybd_event(vk, 0, 0, 0);
            keybd_event(vk, 0, 2, 0); // KEYEVENTF_KEYUP
        }
    }
}

/// Move o volume do Windows em ~1 passo por chamada (cada passo ≈ 2%).
pub fn windows_volume_steps(up: bool, steps: u32) {
    #[cfg(windows)]
    {
        let vk = if up {
            keys::VK_VOLUME_UP
        } else {
            keys::VK_VOLUME_DOWN
        };
        for _ in 0..steps.min(30) {
            keys::tap(vk);
        }
    }
    #[cfg(not(windows))]
    let _ = (up, steps);
}

// ---------------------------------------------------------------- Bluetooth

/// Dispositivos Bluetooth conectados, com bateria quando o Windows a expõe
/// (propriedade PnP `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}` pid 2).
pub fn bluetooth_devices() -> Vec<Device> {
    let script = r#"
$ErrorActionPreference='SilentlyContinue'
$prop='{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2'
Get-PnpDevice -Class Bluetooth -PresentOnly |
  Where-Object { $_.InstanceId -like 'BTHENUM\DEV_*' -and $_.FriendlyName } |
  ForEach-Object {
    $b = (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName $prop).Data
    [pscustomobject]@{ name=$_.FriendlyName; id=$_.InstanceId; battery=$b }
  } | ConvertTo-Json -Compress -Depth 3
"#;
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let text = text.trim();
    if text.is_empty() || text == "null" {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let items: Vec<serde_json::Value> = match v {
        serde_json::Value::Array(a) => a,
        other => vec![other],
    };

    items
        .into_iter()
        .filter_map(|item| {
            let name = item.get("name")?.as_str()?.to_string();
            let id = item.get("id")?.as_str()?.to_string();
            let battery = item.get("battery").and_then(|b| {
                b.as_u64()
                    .or_else(|| b.as_str().and_then(|s| s.parse::<u64>().ok()))
            });
            let level = battery.map(|b| b.clamp(0, 100) as u8);
            Some(Device {
                id: format!("bt:{id}"),
                name,
                vendor: "Bluetooth".into(),
                connection: Connection::Bluetooth,
                battery: level,
                state: if level.is_some() {
                    BatteryState::Discharging
                } else {
                    BatteryState::Unavailable
                },
                caps: Caps::default(),
                controls: Controls::default(),
                note: None,
                controllable: false,
                detail: Some("Bluetooth".into()),
                volume: None,
                chat: None,
            })
        })
        .collect()
}
