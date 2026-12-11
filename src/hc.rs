//! Integração com o HeadsetControl (CLI C++ sobre HID).
//!
//! O HeadsetControl já fala os protocolos de dezenas de headsets. Reimplementar
//! isso em Rust seria inviável, então o PULSE 3D CONTROL o usa como motor: um binário
//! `headsetcontrol.exe` embarcado, consultado em JSON e comandado por flags.

use crate::model::{BatteryState, Caps, Connection, Controls, Device};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Procura o executável ao lado do app (`vendor/`), no diretório atual ou no PATH.
pub fn locate() -> Option<PathBuf> {
    // 1) desenvolvimento: binário ao lado do exe ou em vendor/
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("headsetcontrol.exe"));
            candidates.push(dir.join("vendor").join("headsetcontrol.exe"));
        }
    }
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    // 2) release single-file: extrai o headsetcontrol embutido
    extract_embedded()
}

/// `headsetcontrol.exe` compilado dentro do binário (GPL-3.0, programa separado).
fn extract_embedded() -> Option<PathBuf> {
    let bytes: &[u8] = include_bytes!("../../vendor/headsetcontrol.exe");
    let base = std::env::var("LOCALAPPDATA").ok()?;
    let dir = Path::new(&base).join("Pulse3DControl");
    let path = dir.join("headsetcontrol.exe");
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() == bytes.len() as u64 {
            return Some(path);
        }
    }
    std::fs::create_dir_all(&dir).ok()?;
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

pub fn run(exe: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    hidden(&mut cmd);
    let out = cmd.output().map_err(|e| format!("falha ao executar: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if !out.status.success() {
        let msg = if stderr.trim().is_empty() { stdout } else { stderr };
        return Err(msg.trim().to_string());
    }
    Ok(stdout)
}

/// Consulta todos os headsets suportados presentes.
pub fn probe(exe: &Path) -> Result<Vec<Device>, String> {
    let json = run(exe, &["-o", "json"])?;
    parse(&json)
}

fn parse(json: &str) -> Result<Vec<Device>, String> {
    let root: Value = serde_json::from_str(json).map_err(|e| format!("JSON inválido: {e}"))?;
    let mut out = Vec::new();
    let Some(devices) = root.get("devices").and_then(|d| d.as_array()) else {
        return Ok(out);
    };

    for d in devices {
        let name = d
            .get("device")
            .and_then(|v| v.as_str())
            .unwrap_or("Headset")
            .to_string();
        let vendor = d
            .get("vendor")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let vid = d.get("id_vendor").and_then(|v| v.as_str()).unwrap_or("");
        let pid = d.get("id_product").and_then(|v| v.as_str()).unwrap_or("");

        let caps_list: Vec<String> = d
            .get("capabilities")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .map(|s| s.to_lowercase())
                    .collect()
            })
            .unwrap_or_default();

        let has = |needle: &str| caps_list.iter().any(|c| c.contains(needle));

        let caps = Caps {
            battery: has("battery"),
            sidetone: has("sidetone"),
            lights: has("lights") || has("light"),
            chatmix: has("chatmix"),
            inactive_time: has("inactive"),
            equalizer: has("equalizer"),
            mic_led: has("microphone_mute_led") || has("mic"),
            voice_prompts: has("voice_prompts"),
        };

        let (battery, state, note) = match d.get("battery") {
            Some(b) => {
                let level = b.get("level").and_then(|v| v.as_i64()).unwrap_or(-1);
                let status = b
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BATTERY_UNAVAILABLE")
                    .to_string();
                let charging = status.contains("CHARGING");
                let full = status.contains("FULL");
                let available = level >= 0 && !status.contains("UNAVAILABLE");
                let err = d
                    .get("errors")
                    .and_then(|e| e.get("battery"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                (
                    if available { Some(level.clamp(0, 100) as u8) } else { None },
                    if full {
                        BatteryState::Full
                    } else if charging {
                        BatteryState::Charging
                    } else if available {
                        BatteryState::Discharging
                    } else {
                        BatteryState::Unavailable
                    },
                    err,
                )
            }
            None => (None, BatteryState::Unavailable, None),
        };

        out.push(Device {
            id: format!("hc:{vid}:{pid}:{name}"),
            name,
            vendor,
            connection: Connection::Wireless,
            battery,
            state,
            caps,
            controls: Controls {
                sidetone: 64,
                chatmix: 64,
                lights_on: true,
                inactive_minutes: 0,
                eq_preset: String::new(),
            },
            note,
            controllable: true,
            detail: None,
            volume: None,
            chat: None,
        });
    }
    Ok(out)
}

// ---- comandos ----

pub fn set_sidetone(exe: &Path, level: u8) -> Result<(), String> {
    run(exe, &["-s", &level.to_string()]).map(|_| ())
}

pub fn set_lights(exe: &Path, on: bool) -> Result<(), String> {
    run(exe, &["-l", if on { "1" } else { "0" }]).map(|_| ())
}

pub fn set_chatmix(exe: &Path, level: u8) -> Result<(), String> {
    run(exe, &["-c", &level.to_string()]).map(|_| ())
}

pub fn set_inactive(exe: &Path, minutes: u32) -> Result<(), String> {
    run(exe, &["-i", &minutes.to_string()]).map(|_| ())
}

pub fn set_eq(exe: &Path, preset: &str) -> Result<(), String> {
    run(exe, &["-e", preset]).map(|_| ())
}
