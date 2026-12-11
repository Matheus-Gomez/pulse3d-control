//! Leitor do dongle Sony PS Link (054c:0d5e).
//!
//! O dongle não responde a perguntas: ele **empurra** um relatório de 8 bytes
//! (ID 0xB0) na coleção vendor 0xFF01/0x0020 sempre que algo muda. A receita
//! certa é manter o handle aberto e ler com timeout longo, guardando o último
//! estado — foi assim que o HeadsetControl conseguiu 80% e as sondas de 5 s não.
//!
//! Layout observado (validado apertando botões):
//!   b0 | vol_índice | chat (0-100) | bateria (0-100, 0x80 = carregando) |
//!   flags | flags2 | 0x11 | volume (0-100)

use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default)]
pub struct SonyState {
    pub battery: Option<u8>,
    pub charging: bool,
    /// Volume geral 0-100 (byte 7)
    pub volume: u8,
    /// Volume do chat 0-100 (byte 2)
    pub chat: u8,
    pub raw: [u8; 8],
    pub last_seen: Option<Instant>,
}

pub const VENDOR: u16 = 0x054c;
pub const PRODUCT: u16 = 0x0d5e;
const STATUS_ID: u8 = 0xb0;
const CHARGING: u8 = 0x80;
const USAGE_PAGE: u16 = 0xff01;
const USAGE: u16 = 0x0020;

fn parse(state: &mut SonyState, data: &[u8]) -> bool {
    if data.len() < 8 || data[0] != STATUS_ID {
        return false;
    }
    let mut changed = false;
    let level = data[3];
    if level == CHARGING {
        if !state.charging {
            state.charging = true;
            changed = true;
        }
    } else if level <= 100 {
        if state.battery != Some(level) || state.charging {
            state.battery = Some(level);
            state.charging = false;
            changed = true;
        }
    }
    let volume = data[7].min(100);
    if volume != state.volume {
        state.volume = volume;
        changed = true;
    }
    let chat = data[2].min(100);
    if chat != state.chat {
        state.chat = chat;
        changed = true;
    }
    state.raw.copy_from_slice(&data[..8]);
    state.last_seen = Some(Instant::now());
    changed
}

/// Thread que mantém o handle aberto e publica cada mudança de estado.
pub fn spawn(tx: Sender<SonyState>) {
    std::thread::spawn(move || {
        let Ok(api) = hidapi::HidApi::new() else {
            crate::log("sony: falha ao iniciar hidapi");
            return;
        };
        let path = api
            .device_list()
            .find(|d| {
                d.vendor_id() == VENDOR
                    && d.product_id() == PRODUCT
                    && d.usage_page() == USAGE_PAGE
                    && d.usage() == USAGE
            })
            .map(|d| d.path().to_owned());

        let Some(path) = path else {
            crate::log("sony: dongle não encontrado");
            return;
        };
        let Ok(dev) = api.open_path(&path) else {
            crate::log("sony: falha ao abrir o canal de status");
            return;
        };
        crate::log("sony: canal de status aberto");

        let mut state = SonyState::default();
        let mut buf = [0u8; 64];
        let mut announced = false;
        loop {
            match dev.read_timeout(&mut buf, 10_000) {
                Ok(n) if n > 0 => {
                    if parse(&mut state, &buf[..n]) {
                        if !announced && state.battery.is_some() {
                            announced = true;
                            crate::log(&format!(
                                "sony: bateria {}% vol={} chat={}",
                                state.battery.unwrap_or(0),
                                state.volume,
                                state.chat
                            ));
                        }
                        save(&state);
                        if tx.send(state).is_err() {
                            break;
                        }
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    crate::log(&format!("sony: erro de leitura: {e}"));
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        }
    });
}

/// O dongle está plugado? (enumeração HID, sem abrir o canal)
pub fn detect() -> bool {
    let Ok(api) = hidapi::HidApi::new() else {
        return false;
    };
    api.device_list()
        .any(|d| d.vendor_id() == VENDOR && d.product_id() == PRODUCT)
}

/// Dispositivo sintético para a UI (bateria vem do relatório 0xB0).
pub fn device() -> crate::model::Device {
    use crate::model::*;
    Device {
        id: "sony:0x0d5e".to_string(),
        name: "Sony PULSE 3D".to_string(),
        vendor: "Sony Interactive Entertainment".to_string(),
        connection: Connection::Wireless,
        battery: None,
        state: BatteryState::Unavailable,
        caps: Caps {
            battery: true,
            ..Default::default()
        },
        controls: Controls::default(),
        note: None,
        controllable: false,
        detail: Some("dongle PS Link".to_string()),
        volume: None,
        chat: None,
    }
}

/// Volume 0-100 arredondado para os degraus que o headset usa (10 em 10).
pub fn step(percent: u8) -> u8 {
    (percent / 10).min(10)
}

fn cache_path() -> std::path::PathBuf {
    std::env::temp_dir().join("pulse3d_sony.state")
}

/// Guarda o último estado para o app abrir já com um valor em vez de "sem leitura".
pub fn save(s: &SonyState) {
    let epoch_ms = s
        .last_seen
        .map(|t| t.elapsed().as_millis())
        .unwrap_or(0);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let line = format!(
        "{},{},{},{},{}",
        s.battery.map(|b| b as i32).unwrap_or(-1),
        s.volume,
        s.chat,
        now_ms.saturating_sub(epoch_ms),
        s.charging as u8
    );
    let _ = std::fs::write(cache_path(), line);
}

pub fn load() -> Option<SonyState> {
    let text = std::fs::read_to_string(cache_path()).ok()?;
    let parts: Vec<&str> = text.trim().split(',').collect();
    if parts.len() < 5 {
        return None;
    }
    let battery = parts[0].parse::<i32>().ok()?;
    let volume = parts[1].parse::<u8>().ok()?;
    let chat = parts[2].parse::<u8>().ok()?;
    let saved_ms = parts[3].parse::<u64>().ok()?;
    let charging = parts[4].parse::<u8>().unwrap_or(0) != 0;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(saved_ms);
    let age = Duration::from_millis(now_ms.saturating_sub(saved_ms));
    Some(SonyState {
        battery: if battery >= 0 { Some(battery as u8) } else { None },
        charging,
        volume,
        chat,
        raw: [0; 8],
        last_seen: Some(Instant::now() - age.min(Duration::from_secs(86_400))),
    })
}
