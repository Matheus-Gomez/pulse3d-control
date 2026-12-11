//! Estado da aplicação: cache de dispositivos, histórico, ações e layout.

use crate::model::{BatteryState, Caps, Connection, Controls, Device};
use crate::ui::{self, Palette};
use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Vec2};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;

pub enum Msg {
    Devices(Vec<Device>),
    Error(String),
}

pub enum TrayAction {
    Show,
    Toggle,
    Refresh,
    Quit,
}

pub struct App {
    pub devices: Vec<Device>,
    pub selected: Option<String>,
    pub dark: bool,
    pub rx: Receiver<Msg>,
    pub refresh_tx: Sender<()>,
    pub tray: Option<tray_icon::TrayIcon>,
    pub tray_state: Option<(Option<u8>, bool)>,
    pub last_update: Option<Instant>,
    pub error: Option<String>,
    pub show_settings: bool,
    pub demo: bool,
    pub history: HashMap<String, VecDeque<u8>>,
    pub toast: Option<(String, Instant)>,
    pub tray_rx: Receiver<TrayAction>,
    pub sony_rx: Receiver<crate::sony::SonyState>,
    pub sony: Option<crate::sony::SonyState>,
    pub sony_raw: Option<String>,
    pub logo: Option<egui::TextureHandle>,
    pub confirm_close: bool,
    pub level_fixed: bool,
    pub last_volume: Option<u8>,
    pub popup_open: bool,
    pub sony_present: bool,
    pub last_icon_update: Option<std::time::Instant>,
    pub cfg: crate::config::Config,
    pub s: crate::i18n::Strings,
    pub visible: bool,
    pub first_sync_done: bool,
    pub logic_frames: u64,
    pub diag: Option<String>,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        rx: Receiver<Msg>,
        refresh_tx: Sender<()>,
        tray: Option<tray_icon::TrayIcon>,
        tray_rx: Receiver<TrayAction>,
        sony_rx: Receiver<crate::sony::SonyState>,
        cfg: crate::config::Config,
    ) -> Self {
        install_fonts(&cc.egui_ctx);
                let mut app = Self {
            devices: Vec::new(),
            selected: None,
            dark: true,
            rx,
            refresh_tx,
            tray,
            tray_state: None,
            last_update: None,
            error: None,
            show_settings: false,
            demo: false,
            history: HashMap::new(),
            toast: None,
            tray_rx,
            sony_rx,
            sony: crate::sony::load(),
            sony_raw: None,
            logo: load_logo(&cc.egui_ctx),
            confirm_close: false,
            level_fixed: false,
            last_volume: None,
            popup_open: false,
            sony_present: crate::sony::detect(),
            last_icon_update: None,
            s: cfg.strings(),
            cfg,
            visible: true,
            first_sync_done: false,
            logic_frames: 0,
            diag: None,
        };
        let p = ui::dark();
        ui::apply_style(&cc.egui_ctx, &p);
        app
    }

    /// Se outra instância do app foi aberta, ela deixa um pedido para mostrarmos a janela.
    fn check_show_request(&self) -> bool {
        let flag = std::env::temp_dir().join("pulse3d.show");
        if flag.exists() {
            let _ = std::fs::remove_file(&flag);
            return true;
        }
        false
    }

    /// Aplica o estado lido ao vivo do dongle Sony ao dispositivo correspondente.
    fn apply_sony(&mut self) {
        let Some(s) = self.sony else {
            return;
        };
        for d in &mut self.devices {
            if d.id.contains("0x0d5e") {
                d.battery = s.battery;
                d.state = if s.charging {
                    BatteryState::Charging
                } else if s.battery.is_some() {
                    BatteryState::Discharging
                } else {
                    BatteryState::Unavailable
                };
                d.volume = Some(s.volume);
                d.chat = Some(s.chat);
                d.detail = Some("dongle PS Link".to_string());
                self.sony_raw = Some(
                    s.raw.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
                );
                d.note = None;
            }
        }
    }

    fn empty_state(&self, ui: &mut egui::Ui, p: &Palette) {
        let s = self.s;
        let h = ui.available_height();
        ui.allocate_ui(Vec2::new(ui.available_width(), h * 0.82), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(h * 0.08);
                if let Some(tex) = &self.logo {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(200.0), Sense::hover());
                    ui.painter().image(
                        tex.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                ui.add_space(20.0);
                ui.label(
                    RichText::new(s.select_device)
                        .size(17.0)
                        .color(p.text),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        s.select_hint,
                    )
                    .size(11.5)
                    .color(p.muted),
                );
            });
        });
    }



    fn palette(&self) -> Palette {
        if self.dark {
            ui::dark()
        } else {
            ui::light()
        }
    }

    fn drain_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Devices(devs) => {
                    self.error = None;
                    self.last_update = Some(Instant::now());
                    for d in &devs {
                        if let Some(l) = d.battery {
                            let h = self.history.entry(d.id.clone()).or_default();
                            h.push_back(l);
                            while h.len() > 60 {
                                h.pop_front();
                            }
                        }
                    }
                    let mut entered_demo = false;
                    if !self.first_sync_done {
                        self.first_sync_done = true;
                    }
                    let previous = self.selected.clone();
                    self.devices = devs;
                    if self.sony_present && !self.devices.iter().any(|d| d.id.contains("0x0d5e")) {
                        self.devices.insert(0, crate::sony::device());
                    }
                    let keep = match &previous {
                        Some(id) => {
                            self.devices.iter().any(|d| &d.id == id) || id.starts_with("demo:")
                        }
                        None => false,
                    };
                    if !keep || entered_demo {
                        self.selected = self
                            .devices
                            .iter()
                            .find(|d| d.battery.is_some())
                            .or_else(|| self.devices.first())
                            .map(|d| d.id.clone());
                    }
                    ctx.request_repaint();
                }
                Msg::Error(e) => {
                    self.error = Some(e);
                    ctx.request_repaint();
                }
            }
        }
    }

    fn handle_tray(&mut self, ctx: &egui::Context) {
        while let Ok(action) = self.tray_rx.try_recv() {
            crate::log(match &action {
                TrayAction::Show => "tray: Show",
                TrayAction::Toggle => "tray: Toggle",
                TrayAction::Refresh => "tray: Refresh",
                TrayAction::Quit => "tray: Quit",
            });
            match action {
                TrayAction::Show => {
                    // O shell dispara um clique fantasma quando o ícone é recriado; ignora.
                    if self
                        .last_icon_update
                        .map(|t| t.elapsed() < std::time::Duration::from_secs(3))
                        .unwrap_or(false)
                    {
                        continue;
                    }
                    self.visible = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                }
                TrayAction::Toggle => {
                    self.visible = !self.visible;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(self.visible));
                    if self.visible {
                        }
                }
                TrayAction::Refresh => {
                    let _ = self.refresh_tx.send(());
                }
                TrayAction::Quit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn sync_tray_icon(&mut self) {
        let Some(tray) = self.tray.as_ref() else {
            return;
        };
        let best = self
            .devices
            .iter()
            .filter_map(|d| d.battery.map(|b| (b, d.state == BatteryState::Charging)))
            .min_by_key(|(b, _)| *b);
        let (level, charging) = match best {
            Some((b, c)) => (Some(b), c),
            None => (None, false),
        };
        if self.tray_state == Some((level, charging)) {
            return;
        }
        let rgba = crate::system::battery_icon(level, charging, 32, false);
        if let Ok(icon) = tray_icon::Icon::from_rgba(rgba, 32, 32) {
            let _ = tray.set_icon(Some(icon));
            let tip = match level {
                Some(l) => format!("PULSE 3D CONTROL · {l}%"),
                None => "PULSE 3D CONTROL".to_string(),
            };
            let _ = tray.set_tooltip(Some(&tip));
            self.tray_state = Some((level, charging));
            self.last_icon_update = Some(std::time::Instant::now());
        }
    }

    fn apply(&mut self, result: Result<(), String>, ok_msg: &str) {
        match result {
            Ok(()) => {
                self.toast = Some((ok_msg.to_string(), Instant::now()));
                let _ = self.refresh_tx.send(());
            }
            Err(e) => self.toast = Some((format!("Falhou: {e}"), Instant::now())),
        }
    }

    fn all_devices(&self) -> Vec<Device> {
        if self.demo {
            let mut v = self.devices.clone();
            v.extend(demo_devices());
            v
        } else {
            self.devices.clone()
        }
    }
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    // Logo embutido no executável (não depende da pasta assets)
    let bytes: &[u8] = include_bytes!("../assets/logo.png");
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture("logo", color, egui::TextureOptions::LINEAR))
}

fn install_fonts(ctx: &egui::Context) {
    // Sem fontes embutidas: usa as do Windows (economiza ~1 MB no binário)
    let mut fonts = egui::FontDefinitions::empty();
    let segoe = ["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\seguisb.ttf"];
    for path in segoe {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "segoe".to_string(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push("segoe".to_string());
        }
    }
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\consola.ttf") {
        fonts.font_data.insert(
            "consola".to_string(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push("consola".to_string());
    }
    ctx.set_fonts(fonts);
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let p = self.palette();
        [
            p.bg.r() as f32 / 255.0,
            p.bg.g() as f32 / 255.0,
            p.bg.b() as f32 / 255.0,
            1.0,
        ]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.logic_frames += 1;
        if self.logic_frames < 4 {
            crate::log(&format!(
                "logic #{} devices={} demo={}",
                self.logic_frames,
                self.devices.len(),
                self.demo
            ));
        }
        // Outra instância pediu para mostrar a janela.
        if self.check_show_request() {
            self.visible = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if !self.level_fixed {
            self.level_fixed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        }
        self.drain_messages(ctx);
        while let Ok(s) = self.sony_rx.try_recv() {
            if let Some(prev) = self.last_volume {
                if s.volume != prev {
                    let up = s.volume > prev;
                    let diff = (s.volume as i32 - prev as i32).unsigned_abs();
                    let steps = (diff / 2).max(1);
                    crate::system::windows_volume_steps(up, steps);
                }
            }
            self.last_volume = Some(s.volume);
            self.sony = Some(s);
        }
        self.apply_sony();
        self.handle_tray(ctx);
        self.sync_tray_icon();
        ctx.request_repaint_after(std::time::Duration::from_millis(600));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let p = self.palette();
        ui::apply_style(ui.ctx(), &p);
        let ctx = ui.ctx().clone();

        let devices = self.all_devices();
        self.top_bar(ui, &p);
        self.device_list(ui, &p, &devices);
        self.detail(ui, &p, &devices);
        self.settings_window(&ctx, &p);
        self.close_dialog(&ctx, &p);
        self.diag_window(&ctx, &p);
        self.toast_overlay(&ctx, &p);

        if let Some((_, at)) = &self.toast {
            if at.elapsed().as_secs_f32() > 3.5 {
                self.toast = None;
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }
}

// ------------------------------------------------------------------ topo

impl App {
    fn top_bar(&mut self, ui: &mut egui::Ui, p: &Palette) {
        egui::Panel::top("topbar")
            .exact_size(58.0)
            .frame(
                egui::Frame::NONE
                    .fill(p.panel)
                    .inner_margin(Margin::symmetric(18, 0)),
            )
            .show(ui, |ui| {
                // a barra inteira arrasta; os botões (adicionados depois) têm prioridade
                let bar = ui.max_rect();
                let drag = ui.interact(bar, ui.id().with("bar-drag"), Sense::drag());
                if drag.drag_started() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                ui.horizontal_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(300.0, 30.0), Sense::hover());
                    if let Some(tex) = &self.logo {
                        let inner = egui::Rect::from_center_size(
                            egui::pos2(rect.left() + 15.0, rect.center().y),
                            Vec2::splat(30.0),
                        );
                        ui.painter().image(
                            tex.id(),
                            inner,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        let logo = egui::Rect::from_center_size(
                            egui::pos2(rect.left() + 15.0, rect.center().y),
                            Vec2::splat(30.0),
                        );
                        ui.painter().rect_filled(logo, CornerRadius::same(10), p.accent);
                    }
                    ui.painter().text(
                        egui::pos2(rect.left() + 38.0, rect.center().y - 7.0),
                        egui::Align2::LEFT_CENTER,
                        "PULSE 3D CONTROL",
                        egui::FontId::proportional(14.0),
                        p.text,
                    );
                    ui.painter().text(
                        egui::pos2(rect.left() + 39.0, rect.center().y + 9.0),
                        egui::Align2::LEFT_CENTER,
                        "headsets · bateria",
                        egui::FontId::proportional(10.0),
                        p.muted,
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // ordem Windows: fechar, maximizar, minimizar (da direita para a esquerda)
                        if win_button(ui, WinBtn::Close, p).clicked() {
                            self.confirm_close = true;
                        }
                        if win_button(ui, WinBtn::Max, p).clicked() {
                            let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                            ui.ctx()
                                .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                        }
                        if win_button(ui, WinBtn::Min, p).clicked() {
                            self.visible = false;
                            ui.ctx()
                                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        }
                        ui.add_space(10.0);
                        if icon_shape(ui, Icon::Settings, p).clicked() {
                            self.show_settings = !self.show_settings;
                        }
                        if icon_shape(ui, Icon::Refresh, p).clicked() {
                            let _ = self.refresh_tx.send(());
                        }
                        if icon_shape(ui, Icon::Theme, p).clicked() {
                            self.dark = !self.dark;
                        }
                        ui.add_space(6.0);
                        let dot = if self.error.is_some() { p.danger } else { p.accent };
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.0, dot);
                    });
                });
            });
    }
    fn device_list(&mut self, ui: &mut egui::Ui, p: &Palette, devices: &[Device]) {
        let s = self.s;
        egui::Panel::left("list")
            .exact_size(300.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(p.panel)
                    .inner_margin(Margin::symmetric(14, 16)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui::tab(ui, s.devices, true, p);
                    ui::tab(ui, "Info", false, p);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}", devices.len()))
                                .size(10.0)
                                .color(p.muted),
                        );
                        if self.demo {
                            ui::chip(ui, "DEMO", p.violet, p.violet.gamma_multiply(0.18));
                        }
                    });
                });
                let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), Sense::hover());
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(line.min, Vec2::new(line.width(), 1.0)),
                    CornerRadius::ZERO,
                    Color32::from_white_alpha(30),
                );
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(egui::pos2(line.left(), line.top() + 1.0), Vec2::new(line.width(), 3.0)),
                    CornerRadius::ZERO,
                    p.stroke,
                );
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(egui::pos2(line.left(), line.top() + 4.0), Vec2::new(line.width(), 1.0)),
                    CornerRadius::ZERO,
                    Color32::from_black_alpha(130),
                );
                ui.add_space(8.0);

                let mut clicked: Option<String> = None;
                let mut demo_clicked = false;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for d in devices {
                            let selected = self.selected.as_deref() == Some(d.id.as_str());
                            if device_row(ui, d, selected, p).clicked() {
                                clicked = Some(d.id.clone());
                            }
                            ui.add_space(6.0);
                        }
                        if devices.is_empty() {
                            ui.add_space(20.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(s.no_devices)
                                        .size(12.5)
                                        .color(p.muted),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Conecte um headset ou ligue o Bluetooth.\nQuer só ver o desenho da interface?",
                                    )
                                    .size(10.5)
                                    .color(p.muted),
                                );
                                ui.add_space(10.0);
                                let btn = egui::Button::new(
                                    RichText::new(s.show_demo).size(11.5).color(p.violet),
                                )
                                .fill(p.panel)
                                .corner_radius(CornerRadius::same(8));
                                if ui.add(btn).clicked() {
                                    demo_clicked = true;
                                }
                            });
                        }
                    });
                if let Some(id) = clicked {
                    self.selected = Some(id);
                }
                if demo_clicked {
                    self.demo = true;
                    self.selected = Some("demo:pulse".to_string());
                }

                ui.add_space(8.0);
                let btn = egui::Button::new(RichText::new(s.refresh).size(12.0).color(p.text))
                    .fill(p.card)
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(120.0, 30.0));
                if ui.add(btn).clicked() {
                    let _ = self.refresh_tx.send(());
                }
            });
    }

    fn detail(&mut self, ui: &mut egui::Ui, p: &Palette, devices: &[Device]) {
        let s = self.s;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(p.bg)
                    .inner_margin(Margin::symmetric(22, 18)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let Some(dev) = devices
                            .iter()
                            .find(|d| Some(&d.id) == self.selected.as_ref())
                            .cloned()
                        else {
                            self.empty_state(ui, p);
                            return;
                        };
                        self.header(ui, p, &dev);
                        ui.add_space(20.0);
                        self.controls(ui, p, &dev);
                    });
            });
    }

    fn header(&mut self, ui: &mut egui::Ui, p: &Palette, dev: &Device) {
        let s = self.s;
        let frame = egui::Frame::NONE
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.stroke))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::same(22));
        frame.show(ui, |ui| {

            ui.horizontal(|ui| {
                ui::ring(
                    ui,
                    156.0,
                    12.0,
                    dev.battery,
                    dev.accent(),
                    p,
                    Some(dev.battery_label()),
                    match dev.state {
                        BatteryState::Charging => Some(s.charging.to_string()),
                        BatteryState::Unavailable => Some(s.no_reading.to_string()),
                        _ => dev.detail.clone(),
                    },
                );
                ui.add_space(26.0);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new(&dev.name).size(32.0).color(p.text));
                    ui.add_space(4.0);
                    let sub = if dev.vendor.is_empty() {
                        dev.connection.label().to_string()
                    } else {
                        format!("{} · {}", dev.vendor, dev.connection.label())
                    };
                    ui.label(RichText::new(sub).size(13.0).color(p.muted));
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        let (label, color) = status_chip(dev, p, s);
                        ui::chip(ui, &label, color, color.gamma_multiply(0.16));
                        if dev.caps.any_control() {
                            ui::chip(ui, s.controls, p.violet, p.violet.gamma_multiply(0.18));
                        }
                        if !dev.controllable {
                            ui::chip(ui, s.read_only, p.muted, p.stroke);
                        }
                        if dev.id.starts_with("demo:") {
                            ui::chip(ui, s.demo_badge, p.violet, p.violet.gamma_multiply(0.2));
                        }
                    });
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(tex) = &self.logo {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(150.0), Sense::hover());
                        ui.painter().image(
                            tex.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 55),
                        );
                    }
                    if let Some(hist) = self.history.get(&dev.id) {
                        if hist.len() >= 2 && self.logo.is_none() {
                            sparkline(ui, hist, dev.accent(), p);
                        }
                    }
                });
            });
        });
    }
    fn controls(&mut self, ui: &mut egui::Ui, p: &Palette, dev: &Device) {
        let s = self.s;
        let mut controls = dev.controls.clone();
        let mut changed: Vec<ControlChange> = Vec::new();
        let is_demo = dev.id.starts_with("demo:");
        let enabled = false;
        let _ = (is_demo, &mut controls, &mut changed);

        // Estado lido ao vivo do dongle (relatório 0xB0).
        if dev.volume.is_some() || dev.chat.is_some() {
            ui.horizontal(|ui| {
                ui::label_small(ui, s.live, p);
                ui.label(
                    RichText::new(format!("· {}", s.live_hint))
                        .size(10.5)
                        .color(p.cyan),
                );
            });
            ui.add_space(10.0);
            ui.columns(2, |cols| {
                volume_card(
                    &mut cols[0],
                    p,
                    s.volume_main,
                    dev.volume.unwrap_or(0),
                    p.accent,
                    "M",
                );
                volume_card(
                    &mut cols[1],
                    p,
                    s.volume_chat,
                    dev.chat.unwrap_or(0),
                    p.cyan,
                    "C",
                );
            });
            ui.add_space(6.0);
            ui.label(RichText::new(s.live_note).size(10.5).color(p.muted));
            if let (Some(raw), Some(last)) = (&self.sony_raw, self.sony.and_then(|st| st.last_seen)) {
                let live = raw.split_whitespace().any(|b| b != "00");
                if live {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "{}: há {}s · {raw}",
                            s.last_activity,
                            last.elapsed().as_secs()
                        ))
                        .size(9.5)
                        .color(p.cyan.gamma_multiply(0.8)),
                    );
                }
            }
            ui.add_space(14.0);
        }
        if !dev.caps.any_control() {
            return;
        }



        ui.horizontal(|ui| {
            ui::label_small(ui, s.controls, p);
            if !enabled {
                ui.label(
                    RichText::new("· requer headsetcontrol")
                        .size(10.5)
                        .color(p.muted),
                );
            }
        });
        ui.add_space(8.0);

        ui.columns(2, |cols| {
            ui::card(&mut cols[0], p, p.card, |ui| {
                control_header(ui, p, s.sidetone, s.sidetone_hint, dev.caps.sidetone);
                let r = ui::slider(
                    ui,
                    &mut controls.sidetone,
                    128,
                    p,
                    enabled && dev.caps.sidetone,
                );
                if r.drag_stopped() || r.clicked() {
                    changed.push(ControlChange::Sidetone(controls.sidetone));
                }
                ui.add_space(2.0);
                ui.label(
                    RichText::new(format!("{} / 128", controls.sidetone))
                        .size(11.0)
                        .color(p.muted),
                );
            });
            ui::card(&mut cols[1], p, p.card, |ui| {
                control_header(ui, p, s.chatmix, s.chatmix_hint, dev.caps.chatmix);
                let r = ui::slider(
                    ui,
                    &mut controls.chatmix,
                    128,
                    p,
                    enabled && dev.caps.chatmix,
                );
                if r.drag_stopped() || r.clicked() {
                    changed.push(ControlChange::Chatmix(controls.chatmix));
                }
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("jogo").size(10.5).color(p.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("chat").size(10.5).color(p.muted));
                    });
                });
            });
        });

        ui.add_space(10.0);

        ui.columns(2, |cols| {
            ui::card(&mut cols[0], p, p.card, |ui| {
                control_header(ui, p, s.lights, s.lights_hint, dev.caps.lights);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(s.on).size(13.0).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut on = controls.lights_on;
                        let r = ui::toggle(ui, &mut on, p);
                        if r.changed() {
                            controls.lights_on = on;
                            changed.push(ControlChange::Lights(on));
                        }
                    });
                });
            });
            ui::card(&mut cols[1], p, p.card, |ui| {
                control_header(
                    ui,
                    p,
                    s.auto_off,
                    s.auto_off_hint,
                    dev.caps.inactive_time,
                );
                ui.horizontal(|ui| {
                    for opt in [0u32, 10, 30, 60] {
                        let selected = controls.inactive_minutes == opt;
                        let label = if opt == 0 {
                            s.never.to_string()
                        } else {
                            format!("{opt} {}", s.minutes)
                        };
                        if pill_button(ui, &label, selected, p) {
                            controls.inactive_minutes = opt;
                            changed.push(ControlChange::Inactive(opt));
                        }
                    }
                });
            });
        });

        if dev.caps.equalizer {
            ui.add_space(10.0);
            ui::card(ui, p, p.card, |ui| {
                control_header(ui, p, s.equalizer, s.presets, true);
                ui.horizontal(|ui| {
                    for preset in ["flat", "bass", "treble"] {
                        if pill_button(ui, preset, false, p) {
                            changed.push(ControlChange::Eq(preset.to_string()));
                        }
                    }
                });
            });
        }


    }

    fn footer(&mut self, ui: &mut egui::Ui, p: &Palette, dev: &Device) {
        let s = self.s;
        let mut diag_clicked = false;
        ui::card(ui, p, p.card, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(s.about).size(12.0).strong().color(p.text));
                    ui.add_space(4.0);
                    let mut lines = vec![format!("{}: {}", s.connection, dev.connection.label())];
                    if dev.caps.battery {
                        lines.push(s.battery_supported.into());
                    }
                    if let Some(n) = &dev.note {
                        lines.push(format!("{}: {n}", s.warning));
                    }
                    for l in lines {
                        ui.label(RichText::new(l).size(11.5).color(p.muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    if self.last_update.is_some() {
                        let btn = egui::Button::new(
                            RichText::new(s.diagnostics).size(11.5).color(p.text),
                        )
                        .fill(p.panel)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add(btn).clicked() {
                            diag_clicked = true;
                        }
                        ui.add_space(6.0);
                    }
                    if let Some(last) = self.last_update {
                        ui.label(
                            RichText::new(format!("{} {}s", s.updated_ago, last.elapsed().as_secs()))
                                .size(11.0)
                                .color(p.muted),
                        );
                    }
                });
            });
        });
        if diag_clicked {
            self.run_diagnostic();
        }
    }

    fn run_diagnostic(&mut self) {
        let mut out = String::new();
        out.push_str("PULSE 3D CONTROL — diagnóstico nativo (Rust)\n\n");

        match hidapi::HidApi::new() {
            Ok(api) => {
                let mut found = 0;
                for d in api.device_list() {
                    if d.vendor_id() == crate::sony::VENDOR && d.product_id() == crate::sony::PRODUCT {
                        found += 1;
                        out.push_str(&format!(
                            "Sony 054c:{:04x}  usage_page=0x{:04x} usage=0x{:04x} iface={}\n",
                            d.product_id(),
                            d.usage_page(),
                            d.usage(),
                            d.interface_number()
                        ));
                    }
                }
                if found == 0 {
                    out.push_str("dongle Sony não encontrado no barramento HID\n");
                }
            }
            Err(e) => out.push_str(&format!("falha ao iniciar hidapi: {e}\n")),
        }

        out.push_str("\n--- último estado lido do dongle ---\n");
        match self.sony {
            Some(st) => {
                out.push_str(&format!(
                    "bateria: {}\ncarregando: {}\nvolume geral: {}\nvolume do chat: {}\nrelatório: {}\n",
                    st.battery.map(|b| format!("{b}%")).unwrap_or("—".into()),
                    st.charging,
                    st.volume,
                    st.chat,
                    st.raw.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
                ));
                if let Some(t) = st.last_seen {
                    out.push_str(&format!("há {} s\n", t.elapsed().as_secs()));
                }
            }
            None => out.push_str("nenhum relatório recebido ainda (aperte um botão no headset)\n"),
        }

        out.push_str("\n--- dispositivos detectados ---\n");
        for d in &self.devices {
            out.push_str(&format!(
                "{} · {} · {}\n",
                d.name,
                d.connection.label(),
                d.battery.map(|b| format!("{b}%")).unwrap_or("sem leitura".into())
            ));
        }
        if self.devices.is_empty() {
            out.push_str("(nenhum)\n");
        }

        crate::log("diagnóstico executado");
        self.diag = Some(out);
    }
    fn diag_window(&mut self, ctx: &egui::Context, p: &Palette) {
        if self.diag.is_none() {
            return;
        }
        let mut open = true;
        let text = self.diag.clone().unwrap_or_default();
        egui::Window::new("Diagnóstico do headsetcontrol")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(620.0)
            .frame(
                egui::Frame::NONE
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.stroke))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(text)
                                .monospace()
                                .size(11.0)
                                .color(p.text),
                        )
                        .wrap(),
                    );
                });
            });
        if !open {
            self.diag = None;
        }
    }

    fn close_dialog(&mut self, ctx: &egui::Context, p: &Palette) {
        if !self.confirm_close {
            return;
        }
        // fundo escurecido
        let screen = ctx.viewport_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("close-dim"),
        ))
        .rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha(150));

        egui::Area::new(egui::Id::new("close-modal"))
            .fixed_pos(screen.center() - Vec2::new(180.0, 80.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.stroke))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(22))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 10],
                        blur: 30,
                        spread: 0,
                        color: Color32::from_black_alpha(120),
                    })
                    .show(ui, |ui| {
                        ui.set_width(320.0);
                        ui.label(
                            RichText::new("Fechar o PULSE 3D CONTROL?")
                                .size(15.0)
                                .strong()
                                .color(p.text),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Você pode enviar o app para a bandeja e continuar recebendo a bateria.",
                            )
                            .size(11.5)
                            .color(p.muted),
                        );
                        ui.add_space(18.0);
                        ui.horizontal(|ui| {
                            let b1 = egui::Button::new(
                                RichText::new("Minimizar para a bandeja")
                                    .size(12.0)
                                    .color(p.text),
                            )
                            .fill(p.panel)
                            .corner_radius(CornerRadius::same(8))
                            .min_size(Vec2::new(180.0, 32.0));
                            if ui.add(b1).clicked() {
                                self.confirm_close = false;
                                self.visible = false;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let b2 = egui::Button::new(
                                    RichText::new("Fechar").size(12.0).color(Color32::WHITE),
                                )
                                .fill(Color32::from_rgb(0x2E, 0x86, 0xFF))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(Vec2::new(90.0, 32.0));
                                if ui.add(b2).clicked() {
                                    self.confirm_close = false;
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        });
                        let r = ui.min_rect().expand(22.0);
                        ui::bevel(&ui.ctx().layer_painter(ui.layer_id()), r, 14, p);
                    });
            });
    }
    fn settings_window(&mut self, ctx: &egui::Context, p: &Palette) {
        if !self.show_settings {
            return;
        }
        let s = self.s;
        let screen = ctx.viewport_rect();
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("settings-dim"),
        ))
        .rect_filled(screen, CornerRadius::ZERO, Color32::from_black_alpha(140));

        let mut panel_rect: Option<egui::Rect> = None;
        egui::Area::new(egui::Id::new("settings-panel"))
            .fixed_pos(screen.center() - Vec2::new(190.0, 200.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let fr = egui::Frame::NONE
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.stroke))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(20))
                    .show(ui, |ui| {
                        ui.set_width(340.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(s.settings).size(15.0).strong().color(p.text));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_button(ui, "✕", p).clicked() {
                                    self.show_settings = false;
                                }
                            });
                        });
                        ui.add_space(10.0);
                        let (line, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 3.0),
                            Sense::hover(),
                        );
                        ui.painter().rect_filled(line, CornerRadius::ZERO, p.stroke);
                        ui.add_space(12.0);

                        let mut dark = self.dark;
                        row_toggle(ui, p, s.dark_theme, &mut dark);
                        self.dark = dark;
                        ui.add_space(6.0);
                        let mut demo = self.demo;
                        row_toggle(ui, p, s.demo_data, &mut demo);
                        self.demo = demo;
                        ui.add_space(12.0);
                        ui.label(RichText::new(s.language).size(11.0).color(p.muted));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            for lang in crate::i18n::Lang::ALL {
                                let selected = self.cfg.lang == lang;
                                if pill_button(ui, lang.name(), selected, p) {
                                    self.cfg.lang = lang;
                                    self.s = crate::i18n::strings(lang);
                                    self.cfg.save();
                                }
                            }
                        });
                        ui.add_space(12.0);
                        let mut auto = self.cfg.autostart;
                        row_toggle(ui, p, s.autostart, &mut auto);
                        if auto != self.cfg.autostart {
                            self.cfg.autostart = auto;
                            crate::config::set_autostart(auto);
                            self.cfg.save();
                        }
                        ui.add_space(12.0);
                        let dbtn = egui::Button::new(
                            RichText::new(s.diagnostics).size(11.5).color(p.text),
                        )
                        .fill(p.panel)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(130.0, 30.0));
                        if ui.add(dbtn).clicked() {
                            self.run_diagnostic();
                        }
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(format!(
                                "PULSE 3D CONTROL {} · leitor HID nativo em Rust",
                                env!("CARGO_PKG_VERSION")
                            ))
                            .size(9.5)
                            .color(p.muted),
                        );
                    });
                panel_rect = Some(fr.response.rect);
            });

        if let Some(r) = panel_rect {
            ui::bevel(
                &ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("settings-bevel"),
                )),
                r,
                12,
                p,
            );
        }
    }
    fn toast_overlay(&self, ctx: &egui::Context, p: &Palette) {
        let Some((msg, at)) = &self.toast else {
            return;
        };
        let alpha = (1.0 - (at.elapsed().as_secs_f32() / 3.5)).clamp(0.0, 1.0);
        egui::Area::new(egui::Id::new("toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-24.0, -24.0))
            .show(ctx, |ui| {
                let col = if msg.starts_with("Falhou") {
                    p.danger
                } else {
                    p.accent
                };
                let frame = egui::Frame::NONE
                    .fill(p.card.gamma_multiply(alpha))
                    .stroke(Stroke::new(1.0, col.gamma_multiply(alpha * 0.6)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(14, 9));
                frame.show(ui, |ui| {
                    ui.label(RichText::new(msg).size(12.0).color(p.text.gamma_multiply(alpha)));
                });
            });
    }
}

enum ControlChange {
    Sidetone(u8),
    Chatmix(u8),
    Lights(bool),
    Inactive(u32),
    Eq(String),
}

// ------------------------------------------------------------------ auxiliares

fn row_toggle(ui: &mut egui::Ui, p: &Palette, label: &str, value: &mut bool) {
    let mut v = *value;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0).color(p.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui::toggle(ui, &mut v, p);
        });
    });
    *value = v;
}

enum WinBtn { Min, Max, Close }

fn win_button(ui: &mut egui::Ui, kind: WinBtn, p: &Palette) -> egui::Response {
    // Cores e formas do controle PlayStation:
    // triângulo verde = minimizar · quadrado rosa = maximizar · X azul = fechar
    let color = match kind {
        WinBtn::Min => Color32::from_rgb(0x2E, 0xCC, 0x71),
        WinBtn::Max => Color32::from_rgb(0xE8, 0x43, 0x93),
        WinBtn::Close => Color32::from_rgb(0x2E, 0x86, 0xFF),
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(44.0, 58.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, color.gamma_multiply(0.18));
    }
    let c = rect.center();
    let s = Stroke::new(1.7, color);
    match kind {
        WinBtn::Min => {
            let r = 6.0;
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x, c.y - r * 0.85),
                    egui::pos2(c.x - r, c.y + r * 0.65),
                    egui::pos2(c.x + r, c.y + r * 0.65),
                ],
                Color32::TRANSPARENT,
                s,
            ));
        }
        WinBtn::Max => {
            ui.painter().rect_stroke(
                egui::Rect::from_center_size(c, Vec2::splat(11.0)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
        }
        WinBtn::Close => {
            let d = 5.5;
            ui.painter().line_segment(
                [egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)],
                s,
            );
            ui.painter().line_segment(
                [egui::pos2(c.x + d, c.y - d), egui::pos2(c.x - d, c.y + d)],
                s,
            );
        }
    }
    resp
}

#[derive(Clone, Copy, PartialEq)]
enum Icon { Settings, Refresh, Theme, Close }

fn icon_shape(ui: &mut egui::Ui, kind: Icon, p: &Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), p.card_hover);
    }
    let c = rect.center();
    let col = if resp.hovered() { p.text } else { p.muted };
    let s = Stroke::new(1.5, col);
    match kind {
        Icon::Settings => {
            for (i, dx) in [-6.0f32, 0.0, 6.0].iter().enumerate() {
                let y = c.y + dx;
                ui.painter().line_segment(
                    [egui::pos2(c.x - 7.0, y), egui::pos2(c.x + 7.0, y)],
                    s,
                );
                let kx = c.x + if i % 2 == 0 { 2.5 } else { -2.5 };
                ui.painter().circle_filled(egui::pos2(kx, y), 2.2, col);
            }
        }
        Icon::Refresh => {
            let steps = 26;
            for i in 0..steps {
                let a0 = i as f32 / steps as f32 * std::f32::consts::TAU * 0.82 - 1.2;
                let a1 = (i + 1) as f32 / steps as f32 * std::f32::consts::TAU * 0.82 - 1.2;
                ui.painter().line_segment(
                    [
                        c + Vec2::angled(a0) * 6.5,
                        c + Vec2::angled(a1) * 6.5,
                    ],
                    s,
                );
            }
            let tip = c + Vec2::angled(-1.2) * 6.5;
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    tip + Vec2::new(3.0, -1.0),
                    tip + Vec2::new(0.5, 3.5),
                    tip + Vec2::new(-2.0, -1.0),
                ],
                col,
                Stroke::NONE,
            ));
        }
        Icon::Theme => {
            ui.painter().circle_stroke(c, 6.5, s);
            ui.painter().add(egui::Shape::convex_polygon(
                (0..20)
                    .map(|i| {
                        let a = std::f32::consts::FRAC_PI_2
                            + i as f32 / 19.0 * std::f32::consts::PI;
                        c + Vec2::angled(a) * 6.2
                    })
                    .collect(),
                col.gamma_multiply(0.85),
                Stroke::NONE,
            ));
        }
        Icon::Close => {
            let d = 5.0;
            ui.painter().line_segment(
                [c + Vec2::new(-d, -d), c + Vec2::new(d, d)],
                s,
            );
            ui.painter().line_segment(
                [c + Vec2::new(d, -d), c + Vec2::new(-d, d)],
                s,
            );
        }
    }
    resp
}

fn icon_button(ui: &mut egui::Ui, sym: &str, p: &Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let bg = if resp.hovered() {
        p.card_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        sym,
        egui::FontId::proportional(14.0),
        if resp.hovered() { p.text } else { p.muted },
    );
    resp
}

fn pill_button(ui: &mut egui::Ui, label: &str, selected: bool, p: &Palette) -> bool {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(11.5),
        p.text,
    );
    let size = Vec2::new(galley.size().x + 20.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if selected {
        p.accent.gamma_multiply(0.18)
    } else if resp.hovered() {
        p.card_hover
    } else {
        p.panel
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    if selected {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, p.accent.gamma_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.5),
        if selected { p.accent } else { p.text },
    );
    resp.clicked()
}

fn device_row(ui: &mut egui::Ui, d: &Device, selected: bool, p: &Palette) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
    let bg = if selected {
        p.card_active
    } else if resp.hovered() {
        p.card_hover
    } else {
        p.card
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            CornerRadius::ZERO,
            p.cyan,
        );
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0, p.accent.gamma_multiply(0.55)),
            egui::StrokeKind::Inside,
        );
    }

    let ring_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 26.0, rect.center().y),
        Vec2::splat(28.0),
    );
    ui::paint_ring(ui.painter(), ring_rect, 2.5, d.battery, d.accent(), p, None, None);

    let tx = rect.left() + 48.0;
    ui.painter().text(
        egui::pos2(tx, rect.center().y - 9.0),
        egui::Align2::LEFT_CENTER,
        &d.name,
        egui::FontId::proportional(12.5),
        p.text,
    );
    let sub = match d.battery {
        Some(_) => d.connection.label().to_string(),
        None => format!("{} · sem leitura", d.connection.label()),
    };
    ui.painter().text(
        egui::pos2(tx, rect.center().y + 9.0),
        egui::Align2::LEFT_CENTER,
        sub,
        egui::FontId::proportional(10.5),
        p.muted,
    );
    if let Some(l) = d.battery {
        ui.painter().text(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            format!("{l}%"),
            egui::FontId::proportional(12.5),
            d.accent(),
        );
    }
    resp
}

fn control_header(ui: &mut egui::Ui, p: &Palette, title: &str, sub: &str, supported: bool) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(13.5).strong().color(if supported {
                p.text
            } else {
                p.muted
            }));
            ui.label(RichText::new(sub).size(10.5).color(p.muted));
        });
        if !supported {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui::chip(ui, "n/d", p.muted, p.stroke);
            });
        }
    });
    ui.add_space(10.0);
}

fn status_chip(dev: &Device, p: &Palette, s: crate::i18n::Strings) -> (String, Color32) {
    match dev.state {
        BatteryState::Charging => (s.charging.to_string(), Color32::from_rgb(0x38, 0xBD, 0xF8)),
        BatteryState::Full => (s.full.to_string(), p.accent),
        BatteryState::Discharging => {
            let l = dev.battery.unwrap_or(0);
            if l <= 15 {
                (s.critical_battery.to_string(), p.danger)
            } else if l <= 35 {
                (s.low_battery.to_string(), Color32::from_rgb(0xFB, 0xBF, 0x24))
            } else {
                (s.connected.to_string(), p.accent)
            }
        }
        BatteryState::Unavailable => (s.no_reading.to_string(), p.muted),
    }
}

fn volume_card(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    value: u8,
    color: Color32,
    _mark: &str,
) {
    ui::card(ui, p, p.card, |ui| {
        ui.label(RichText::new(label).size(11.0).color(p.muted));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{value}")).size(38.0).color(color));
            ui.with_layout(Layout::right_to_left(Align::BOTTOM), |ui| {
                ui.label(
                    RichText::new(if value >= 100 { "MAX" } else { "%" })
                        .size(10.5)
                        .color(p.muted),
                );
            });
        });
        ui.add_space(10.0);

        // sulco rebaixado: sombra em cima, brilho embaixo
        let (bar, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 30.0),
            Sense::hover(),
        );
        let groove = egui::Rect::from_center_size(bar.center(), Vec2::new(bar.width(), 24.0));
        ui.painter().rect_filled(groove, CornerRadius::same(4), p.bg);
        ui.painter().rect_stroke(
            groove,
            CornerRadius::same(4),
            Stroke::new(1.0, Color32::from_black_alpha(120)),
            egui::StrokeKind::Inside,
        );
        ui.painter().line_segment(
            [
                egui::pos2(groove.left() + 3.0, groove.top() + 0.5),
                egui::pos2(groove.right() - 3.0, groove.top() + 0.5),
            ],
            Stroke::new(1.0, Color32::from_black_alpha(90)),
        );
        ui.painter().line_segment(
            [
                egui::pos2(groove.left() + 3.0, groove.bottom() - 0.5),
                egui::pos2(groove.right() - 3.0, groove.bottom() - 0.5),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(14)),
        );

        // segmentos com folga e relevo
        let segs = 10usize;
        let gap = 8.0;
        let inner = groove.shrink2(Vec2::new(6.0, 6.0));
        let w = (inner.width() - gap * (segs as f32 - 1.0)) / segs as f32;
        for i in 0..segs {
            let x = inner.left() + i as f32 * (w + gap);
            let r = egui::Rect::from_min_size(
                egui::pos2(x, inner.top()),
                Vec2::new(w.max(1.0), inner.height()),
            );
            let on = (i as f32 + 0.5) / segs as f32 <= value as f32 / 100.0;
            if on {
                ui.painter().rect_filled(r, CornerRadius::same(2), color);
                // brilho superior
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(r.min, Vec2::new(r.width(), 2.0)),
                    CornerRadius::same(1),
                    Color32::from_white_alpha(48),
                );
                // sombra inferior
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(r.left(), r.bottom() - 2.0),
                        Vec2::new(r.width(), 2.0),
                    ),
                    CornerRadius::same(1),
                    Color32::from_black_alpha(60),
                );
            } else {
                ui.painter().rect_filled(
                    r,
                    CornerRadius::same(2),
                    Color32::from_black_alpha(70),
                );
            }
        }
    });
}


fn meter(ui: &mut egui::Ui, p: &Palette, label: &str, value: u8, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(12.0).color(p.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{value}"))
                    .size(12.0)
                    .strong()
                    .color(color),
            );
            // barra segmentada (o headset anda de 10 em 10)
            let (rect, _) = ui.allocate_exact_size(Vec2::new(160.0, 8.0), Sense::hover());
            let segs = 10usize;
            let gap = 3.0;
            let w = (rect.width() - gap * (segs as f32 - 1.0)) / segs as f32;
            for i in 0..segs {
                let x = rect.left() + i as f32 * (w + gap);
                let r = egui::Rect::from_min_size(
                    egui::pos2(x, rect.top()),
                    Vec2::new(w, rect.height()),
                );
                let on = (i as f32 + 0.5) / segs as f32 <= value as f32 / 100.0;
                let c = if on { color } else { p.stroke };
                ui.painter().rect_filled(r, CornerRadius::same(2), c);
            }
        });
    });
}

fn sparkline(ui: &mut egui::Ui, hist: &VecDeque<u8>, color: Color32, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(150.0, 54.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), p.panel);
    if hist.len() < 2 {
        return;
    }
    let min = *hist.iter().min().unwrap() as f32;
    let max = *hist.iter().max().unwrap() as f32;
    let span = (max - min).max(6.0);
    let n = hist.len();
    let pts: Vec<egui::Pos2> = hist
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = rect.left() + 8.0 + (rect.width() - 16.0) * i as f32 / (n - 1) as f32;
            let y = rect.bottom() - 8.0 - (rect.height() - 16.0) * ((*v as f32 - min) / span);
            egui::pos2(x, y)
        })
        .collect();
    for w in pts.windows(2) {
        ui.painter()
            .line_segment([w[0], w[1]], Stroke::new(1.8, color));
    }
    if let Some(last) = pts.last() {
        ui.painter().circle_filled(*last, 3.0, color);
    }
}





fn demo_devices() -> Vec<Device> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    vec![
        Device {
            id: "demo:pulse".into(),
            name: "PULSE Elite".into(),
            vendor: "Sony Interactive Entertainment".into(),
            connection: Connection::Wireless,
            battery: Some((72 + (seed % 7)) as u8),
            state: BatteryState::Discharging,
            caps: Caps {
                battery: true,
                sidetone: true,
                chatmix: true,
                lights: false,
                inactive_time: true,
                equalizer: true,
                ..Default::default()
            },
            controls: Controls {
                sidetone: 74,
                chatmix: 96,
                lights_on: true,
                inactive_minutes: 30,
                eq_preset: "flat".into(),
            },
            note: Some("demonstração".into()),
            controllable: true,
            detail: Some("sem fio".into()),
            volume: None,
            chat: None,
        },
        Device {
            id: "demo:arctis".into(),
            name: "Arctis Nova 7".into(),
            vendor: "SteelSeries".into(),
            connection: Connection::Usb,
            battery: Some(41),
            state: BatteryState::Discharging,
            caps: Caps {
                battery: true,
                sidetone: true,
                chatmix: true,
                lights: false,
                inactive_time: true,
                ..Default::default()
            },
            controls: Controls {
                sidetone: 40,
                chatmix: 64,
                lights_on: false,
                inactive_minutes: 10,
                eq_preset: String::new(),
            },
            note: Some("demonstração".into()),
            controllable: true,
            detail: Some("USB".into()),
            volume: None,
            chat: None,
        },
        Device {
            id: "demo:dualsense".into(),
            name: "DualSense".into(),
            vendor: "Sony".into(),
            connection: Connection::Bluetooth,
            battery: Some(92),
            state: BatteryState::Charging,
            caps: Caps {
                battery: true,
                ..Default::default()
            },
            controls: Controls::default(),
            note: Some("demonstração".into()),
            controllable: false,
            detail: Some("Bluetooth".into()),
            volume: None,
            chat: None,
        },
    ]
}

