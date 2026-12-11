#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! PULSE 3D CONTROL — painel unificado de headsets e bateria.

mod app;
mod config;
mod hc;
mod i18n;
mod model;
mod sony;
mod system;
mod ui;

use app::{App, Msg, TrayAction};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

fn main() -> eframe::Result<()> {
    // Instância única: abrir o app de novo apenas traz a janela existente à frente.
    if !acquire_single_instance() {
        let _ = std::fs::write(std::env::temp_dir().join("pulse3d.show"), b"1");
        return Ok(());
    }
    let _ = std::fs::remove_file(std::env::temp_dir().join("pulse3d.show"));

    let (tx, rx) = channel::<Msg>();
    let (refresh_tx, refresh_rx) = channel::<()>();
    let (tray_tx, tray_rx) = channel::<TrayAction>();
    let (sony_tx, sony_rx) = channel::<sony::SonyState>();
    let cfg = config::Config::load();

    sony::spawn(sony_tx);
    std::thread::spawn(move || worker(tx, refresh_rx));

    // Efeitos nativos (cantos arredondados + backdrop) depois que a janela existe.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(700));
        system::apply_window_effects("PULSE 3D CONTROL");
    });

    let icon_rgba = load_window_icon().unwrap_or_else(|| system::battery_icon(Some(88), false, 64, true));
    let icon = egui::IconData {
        rgba: icon_rgba,
        width: 64,
        height: 64,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("PULSE 3D CONTROL")
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([940.0, 640.0])
            .with_decorations(false)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "PULSE 3D CONTROL",
        options,
        Box::new(move |cc| {
            let tray = create_tray(tray_tx, cfg.strings());
            log(if tray.is_some() { "bandeja criada" } else { "bandeja FALHOU" });
            Ok(Box::new(App::new(cc, rx, refresh_tx, tray, tray_rx, sony_rx, cfg)))
        }),
    )
}

/// Garante uma única instância. Retorna `false` se já havia outra rodando.
fn acquire_single_instance() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateMutexW(
                attrs: *const core::ffi::c_void,
                initial: i32,
                name: *const u16,
            ) -> isize;
            fn GetLastError() -> u32;
        }
        let name: Vec<u16> = "Local\\PULSE 3D CONTROL_SingleInstance\0".encode_utf16().collect();
        unsafe {
            // O handle fica aberto de propósito por toda a vida do processo.
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            return handle != 0 && GetLastError() != 183; // ERROR_ALREADY_EXISTS
        }
    }
    #[cfg(not(windows))]
    true
}

pub fn log(msg: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("pulse3d.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{msg}");
    }
}

fn load_window_icon() -> Option<Vec<u8>> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets").join("logo.png"));
            candidates.push(dir.join("logo.png"));
            if let Some(up) = dir.parent().and_then(|d| d.parent()) {
                candidates.push(up.join("assets").join("logo.png"));
            }
        }
    }
    candidates.push(std::path::PathBuf::from("assets/logo.png"));
    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let img = img.resize_exact(64, 64, image::imageops::FilterType::Triangle);
                return Some(img.to_rgba8().into_raw());
            }
        }
    }
    None
}

fn worker(tx: Sender<Msg>, refresh_rx: Receiver<()>) {
    log("worker iniciado");
    loop {
        let mut devices = Vec::new();
        match hc::locate() {
            Some(exe) => match hc::probe(&exe) {
                Ok(d) => {
                    log(&format!("probe ok: {} dispositivos ({})", d.len(), exe.display()));
                    devices.extend(d);
                }
                Err(e) => {
                    log(&format!("probe erro: {e}"));
                    let _ = tx.send(Msg::Error(e));
                }
            },
            None => log("headsetcontrol não localizado"),
        }
        let bt = system::bluetooth_devices();
        log(&format!("bluetooth: {} dispositivos", bt.len()));
        devices.extend(bt);
        devices.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        log(&format!("enviando {} dispositivos", devices.len()));

        if tx.send(Msg::Devices(devices)).is_err() {
            break;
        }
        match refresh_rx.recv_timeout(Duration::from_secs(8)) {
            Ok(_) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn create_tray(tx: Sender<TrayAction>, s: i18n::Strings) -> Option<tray_icon::TrayIcon> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};

    let menu = Menu::new();
    let show = MenuItem::new(s.tray_show_hide, true, None);
    let refresh = MenuItem::new(s.tray_refresh, true, None);
    let quit = MenuItem::new(s.tray_quit, true, None);
    menu.append_items(&[&show, &refresh, &quit]).ok()?;
    let icon = Icon::from_rgba(system::battery_icon(None, false, 32, false), 32, 32).ok()?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("PULSE 3D CONTROL")
        .with_icon(icon)
        .build()
        .ok()?;

    let show_id = show.id().clone();
    let refresh_id = refresh.id().clone();
    let quit_id = quit.id().clone();

    std::thread::spawn(move || loop {
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == show_id {
                let _ = tx.send(TrayAction::Toggle);
            } else if ev.id == refresh_id {
                let _ = tx.send(TrayAction::Refresh);
            } else if ev.id == quit_id {
                let _ = tx.send(TrayAction::Quit);
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click { button_state, .. } = ev {
                if matches!(button_state, tray_icon::MouseButtonState::Up) {
                    let _ = tx.send(TrayAction::Show);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(70));
    });

    Some(tray)
}
