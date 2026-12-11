//! Configuração persistida e autostart no Windows.

use crate::i18n::{Lang, Strings};
use std::path::PathBuf;

pub struct Config {
    pub lang: Lang,
    pub autostart: bool,
}

fn dir() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| std::env::temp_dir().display().to_string());
    PathBuf::from(base).join("Pulse3DControl")
}

fn path() -> PathBuf {
    dir().join("config.ini")
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: Lang::PtBr,
            autostart: false,
        }
    }
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = Config::default();
        if let Ok(text) = std::fs::read_to_string(path()) {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "lang" => cfg.lang = Lang::from_code(v),
                        "autostart" => cfg.autostart = v.trim() == "1" || v.trim() == "true",
                        _ => {}
                    }
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        let text = format!(
            "# PULSE 3D CONTROL\nlang={}\nautostart={}\n",
            self.lang.code(),
            if self.autostart { 1 } else { 0 }
        );
        let _ = std::fs::write(path(), text);
    }

    pub fn strings(&self) -> Strings {
        crate::i18n::strings(self.lang)
    }
}

/// Liga/desliga a entrada em `HKCU\...\Run`.
pub fn set_autostart(enabled: bool) {
    let exe = std::env::current_exe().unwrap_or_default();
    let key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    if enabled {
        let _ = std::process::Command::new("reg")
            .args([
                "add",
                key,
                "/v",
                "Pulse3DControl",
                "/t",
                "REG_SZ",
                "/d",
                &format!("\"{}\"", exe.display()),
                "/f",
            ])
            .output();
    } else {
        let _ = std::process::Command::new("reg")
            .args(["delete", key, "/v", "Pulse3DControl", "/f"])
            .output();
    }
}

pub fn autostart_enabled() -> bool {
    let out = std::process::Command::new("reg")
        .args([
            "query",
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            "/v",
            "Pulse3DControl",
        ])
        .output();
    match out {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}
