//! Estado da aplicação: cache de dispositivos, histórico, ações e layout.

use crate::hc;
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
    pub exe: Option<PathBuf>,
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
    ) -> Self {
        install_fonts(&cc.egui_ctx);
        let exe = hc::locate();
        let mut app = Self {
            devices: Vec::new(),
            selected: None,
            dark: true,
            exe,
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
            visible: true,
            first_sync_done: false,
            logic_frames: 0,
            diag: None,
        };
        let p = ui::dark();
        ui::apply_style(&cc.egui_ctx, &p);
        if app.exe.is_none() {
            app.error = Some("headsetcontrol.exe não encontrado — controles desativados.".into());
        }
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
                ui.add_space(18.0);
                ui.label(
                    RichText::new("Selecione um dispositivo")
                        .size(17.0)
                        .color(p.text),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Bateria e volumes do seu headset, lidos direto do dongle.",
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
                    self.visible = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayAction::Toggle => {
                    self.visible = !self.visible;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(self.visible));
                    if self.visible {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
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
    candidates.push(std::path::PathBuf::from("../assets/logo.png"));

    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                return Some(ctx.load_texture("logo", color, egui::TextureOptions::LINEAR));
            }
        }
    }
    None
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for path in ["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\seguisb.ttf"] {
        if let Ok(bytes) = std::fs::read(path) {
            let name = "segoe".to_string();
            fonts.font_data.insert(
                name.clone(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                list.insert(0, name);
            }
        }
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
        self.drain_messages(ctx);
        while let Ok(s) = self.sony_rx.try_recv() {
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
                ui.horizontal_centered(|ui| {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(360.0, 30.0), Sense::drag());
                    if resp.drag_started() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    let logo = egui::Rect::from_center_size(
                        egui::pos2(rect.left() + 15.0, rect.center().y),
                        Vec2::splat(30.0),
                    );
                    if let Some(tex) = &self.logo {
                        let inner = egui::Rect::from_center_size(logo.center(), Vec2::splat(30.0));
                        ui.painter().image(
                            tex.id(),
                            inner,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter().rect_filled(logo, CornerRadius::same(10), p.accent);
                        ui.painter().text(
                            logo.center(),
                            egui::Align2::CENTER_CENTER,
                            "A",
                            egui::FontId::proportional(17.0),
                            Color32::from_rgb(0x07, 0x12, 0x0F),
                        );
                    }
                    ui.painter().text(
                        egui::pos2(logo.right() + 11.0, rect.center().y - 7.0),
                        egui::Align2::LEFT_CENTER,
                        "PULSE 3D CONTROL",
                        egui::FontId::proportional(14.5),
                        p.text,
                    );
                    ui.painter().text(
                        egui::pos2(logo.right() + 12.0, rect.center().y + 9.0),
                        egui::Align2::LEFT_CENTER,
                        "headsets · bateria",
                        egui::FontId::proportional(10.5),
                        p.muted,
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, "✕", p).clicked() {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        if icon_button(ui, "—", p).clicked() {
                            ui.ctx()
                                .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        let theme_sym = if self.dark { "☀" } else { "☾" };
                        if icon_button(ui, theme_sym, p).clicked() {
                            self.dark = !self.dark;
                        }
                        if icon_button(ui, "⟳", p).clicked() {
                            let _ = self.refresh_tx.send(());
                        }
                        if icon_button(ui, "⚙", p).clicked() {
                            self.show_settings = !self.show_settings;
                        }
                        ui.add_space(4.0);
                        let dot = if self.error.is_some() { p.danger } else { p.accent };
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.0, dot);
                    });
                });
            });
    }

    fn device_list(&mut self, ui: &mut egui::Ui, p: &Palette, devices: &[Device]) {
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
                    ui::label_small(ui, "Dispositivos", p);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}", devices.len()))
                                .size(10.5)
                                .color(p.muted),
                        );
                        if self.demo {
                            ui::chip(ui, "DEMO", p.violet, p.violet.gamma_multiply(0.18));
                        }
                    });
                });
                ui.add_space(10.0);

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
                                    RichText::new("Nenhum dispositivo")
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
                                    RichText::new("Ver demonstração").size(11.5).color(p.violet),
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
                let btn = egui::Button::new(RichText::new("Atualizar").size(12.0).color(p.text))
                    .fill(p.card)
                    .corner_radius(CornerRadius::same(9))
                    .min_size(Vec2::new(120.0, 30.0));
                if ui.add(btn).clicked() {
                    let _ = self.refresh_tx.send(());
                }
            });
    }

    fn detail(&mut self, ui: &mut egui::Ui, p: &Palette, devices: &[Device]) {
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
                        ui.add_space(18.0);
                        self.controls(ui, p, &dev);
                        ui.add_space(18.0);
                        self.footer(ui, p, &dev);
                    });
            });
    }

    fn header(&mut self, ui: &mut egui::Ui, p: &Palette, dev: &Device) {
        let frame = egui::Frame::NONE
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.stroke))
            .corner_radius(CornerRadius::same(18))
            .inner_margin(Margin::same(20));
        frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui::ring(
                    ui,
                    132.0,
                    10.0,
                    dev.battery,
                    dev.accent(),
                    p,
                    Some(dev.battery_label()),
                    match dev.state {
                        BatteryState::Charging => Some("carregando".to_string()),
                        BatteryState::Unavailable => Some("sem leitura".to_string()),
                        _ => dev.detail.clone(),
                    },
                );
                ui.add_space(24.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        ui::glyph(
                            ui.painter(),
                            r,
                            crate::model::device_glyph(&dev.name),
                            p.muted,
                        );
                        ui.label(RichText::new(&dev.name).size(26.0).strong().color(p.text));
                    });
                    ui.add_space(3.0);
                    let sub = if dev.vendor.is_empty() {
                        dev.connection.label().to_string()
                    } else {
                        format!("{} · {}", dev.vendor, dev.connection.label())
                    };
                    ui.label(RichText::new(sub).size(12.5).color(p.muted));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let (label, color) = status_chip(dev, p);
                        ui::chip(ui, &label, color, color.gamma_multiply(0.15));
                        if dev.caps.any_control() {
                            ui::chip(ui, "controles", p.violet, p.violet.gamma_multiply(0.16));
                        }
                        if !dev.controllable {
                            ui::chip(ui, "somente leitura", p.muted, p.stroke);
                        }
                        if dev.id.starts_with("demo:") {
                            ui::chip(ui, "dados de demonstração", p.violet, p.violet.gamma_multiply(0.18));
                        }
                    });
                });

                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    if let Some(hist) = self.history.get(&dev.id) {
                        if hist.len() >= 2 {
                            sparkline(ui, hist, dev.accent(), p);
                        }
                    }
                });
            });
        });
    }

    fn controls(&mut self, ui: &mut egui::Ui, p: &Palette, dev: &Device) {
        let mut controls = dev.controls.clone();
        let mut changed: Vec<ControlChange> = Vec::new();
        let is_demo = dev.id.starts_with("demo:");
        let enabled = dev.controllable && self.exe.is_some() && !is_demo;

        // Estado lido ao vivo do dongle (relatório 0xB0).
        if dev.volume.is_some() || dev.chat.is_some() {
            ui.horizontal(|ui| {
                ui::label_small(ui, "Ao vivo do headset", p);
                ui.label(
                    RichText::new("· lido do dongle, sem software da Sony")
                        .size(10.5)
                        .color(p.violet),
                );
            });
            ui.add_space(8.0);
            ui::card(ui, p, p.card, |ui| {
                meter(ui, p, "Volume geral", dev.volume.unwrap_or(0), p.accent);
                ui.add_space(10.0);
                meter(
                    ui,
                    p,
                    "Volume do chat",
                    dev.chat.unwrap_or(0),
                    Color32::from_rgb(0x38, 0xBD, 0xF8),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Atualiza sozinho quando você aperta volume, chat ou desliga o headset.",
                    )
                    .size(10.5)
                    .color(p.muted),
                );
                if let (Some(raw), Some(last)) = (&self.sony_raw, self.sony.and_then(|s| s.last_seen)) {
                    let live = raw.split_whitespace().any(|b| b != "00");
                    if live {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "última atividade: há {}s · {raw}",
                                last.elapsed().as_secs()
                            ))
                            .size(10.0)
                            .color(p.cyan),
                        );
                    }
                }
            });
            ui.add_space(12.0);
        }


        if !dev.caps.any_control() {
            ui.horizontal(|ui| {
                ui::label_small(ui, "Controles", p);
            });
            ui.add_space(8.0);
            ui::card(ui, p, p.card, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                    ui::glyph(ui.painter(), r, crate::model::Glyph::Device, p.muted);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Sem controles expostos")
                                .size(13.0)
                                .strong()
                                .color(p.text),
                        );
                        ui.label(
                            RichText::new(
                                "O HeadsetControl reconhece este modelo, mas anuncia apenas `battery` — o firmware do dongle não expõe sidetone, EQ, LEDs nem chatmix ao PC.",
                            )
                            .size(10.5)
                            .color(p.muted),
                        );
                        ui.add_space(6.0);
                        let mut caps: Vec<&str> = Vec::new();
                        if dev.caps.battery {
                            caps.push("battery");
                        }
                        if dev.caps.sidetone {
                            caps.push("sidetone");
                        }
                        if dev.caps.chatmix {
                            caps.push("chatmix");
                        }
                        if dev.caps.lights {
                            caps.push("lights");
                        }
                        if dev.caps.equalizer {
                            caps.push("equalizer");
                        }
                        if dev.caps.inactive_time {
                            caps.push("inactive_time");
                        }
                        let caps_txt = if caps.is_empty() {
                            "nenhuma".to_string()
                        } else {
                            caps.join(", ")
                        };
                        ui.label(
                            RichText::new(format!("capacidades reportadas: {caps_txt}"))
                                .size(10.0)
                                .color(p.violet),
                        );
                        if let Some(n) = &dev.note {
                            ui.label(
                                RichText::new(format!("último erro: {n}"))
                                    .size(10.0)
                                    .color(p.danger),
                            );
                        }
                    });
                });
            });
            return;
        }

        ui.horizontal(|ui| {
            ui::label_small(ui, "Controles", p);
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
                control_header(ui, p, "Sidetone", "ouça sua própria voz", dev.caps.sidetone);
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
                control_header(ui, p, "Chatmix", "jogo ↔ chat", dev.caps.chatmix);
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
                control_header(ui, p, "Iluminação", "LEDs do headset", dev.caps.lights);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Ligada").size(13.0).color(p.text));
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
                    "Desligar sozinho",
                    "minutos sem uso",
                    dev.caps.inactive_time,
                );
                ui.horizontal(|ui| {
                    for opt in [0u32, 10, 30, 60] {
                        let selected = controls.inactive_minutes == opt;
                        let label = if opt == 0 {
                            "nunca".to_string()
                        } else {
                            format!("{opt} min")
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
                control_header(ui, p, "Equalizador", "presets", true);
                ui.horizontal(|ui| {
                    for preset in ["flat", "bass", "treble"] {
                        if pill_button(ui, preset, false, p) {
                            changed.push(ControlChange::Eq(preset.to_string()));
                        }
                    }
                });
            });
        }

        if let Some(exe) = self.exe.clone() {
            for c in changed {
                let res = match c {
                    ControlChange::Sidetone(v) => hc::set_sidetone(&exe, v),
                    ControlChange::Chatmix(v) => hc::set_chatmix(&exe, v),
                    ControlChange::Lights(v) => hc::set_lights(&exe, v),
                    ControlChange::Inactive(v) => hc::set_inactive(&exe, v),
                    ControlChange::Eq(v) => hc::set_eq(&exe, &v),
                };
                self.apply(res, "Aplicado");
            }
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui, p: &Palette, dev: &Device) {
        let mut diag_clicked = false;
        ui::card(ui, p, p.card, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Sobre").size(12.0).strong().color(p.text));
                    ui.add_space(4.0);
                    let mut lines = vec![format!("Conexão: {}", dev.connection.label())];
                    if dev.caps.battery {
                        lines.push("Bateria: suportada".into());
                    }
                    if let Some(n) = &dev.note {
                        lines.push(format!("Aviso: {n}"));
                    }
                    for l in lines {
                        ui.label(RichText::new(l).size(11.5).color(p.muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    if self.last_update.is_some() {
                        let btn = egui::Button::new(
                            RichText::new("Diagnóstico").size(11.5).color(p.text),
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
                            RichText::new(format!("atualizado há {}s", last.elapsed().as_secs()))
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
        let Some(exe) = self.exe.clone() else {
            self.diag = Some("headsetcontrol.exe não encontrado.".to_string());
            return;
        };
        let mut out = String::new();
        out.push_str("$ headsetcontrol --capabilities\n");
        match hc::run(&exe, &["--capabilities"]) {
            Ok(s) => out.push_str(&s),
            Err(e) => out.push_str(&format!("erro: {e}\n")),
        }
        out.push_str("\n$ headsetcontrol -b\n");
        match hc::run(&exe, &["-b"]) {
            Ok(s) => out.push_str(&s),
            Err(e) => out.push_str(&format!("erro: {e}\n")),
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

    fn settings_window(&mut self, ctx: &egui::Context, p: &Palette) {
        let mut open = self.show_settings;
        egui::Window::new("Ajustes")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                egui::Frame::NONE
                    .fill(p.card)
                    .stroke(Stroke::new(1.0, p.stroke))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.set_width(320.0);
                let mut dark = self.dark;
                row_toggle(ui, p, "Tema escuro", &mut dark);
                self.dark = dark;
                ui.add_space(4.0);
                let mut demo = self.demo;
                row_toggle(ui, p, "Dados de demonstração", &mut demo);
                self.demo = demo;
                ui.add_space(12.0);
                ui.label(
                    RichText::new(match &self.exe {
                        Some(path) => format!("headsetcontrol: {}", path.display()),
                        None => "headsetcontrol: não encontrado".to_string(),
                    })
                    .size(10.5)
                    .color(p.muted),
                );
            });
        self.show_settings = open;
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
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 62.0), Sense::click());
    let bg = if selected {
        p.card_active
    } else if resp.hovered() {
        p.card_hover
    } else {
        p.card
    };
    ui.painter().rect_filled(rect, CornerRadius::same(12), bg);
    if selected {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(12),
            Stroke::new(1.0, p.accent.gamma_multiply(0.55)),
            egui::StrokeKind::Inside,
        );
    }

    let ring_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 34.0, rect.center().y),
        Vec2::splat(38.0),
    );
    ui::paint_ring(ui.painter(), ring_rect, 3.0, d.battery, d.accent(), p, None, None);

    let tx = rect.left() + 62.0;
    ui.painter().text(
        egui::pos2(tx, rect.center().y - 9.0),
        egui::Align2::LEFT_CENTER,
        &d.name,
        egui::FontId::proportional(13.5),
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
            egui::pos2(rect.right() - 14.0, rect.center().y),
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

fn status_chip(dev: &Device, p: &Palette) -> (String, Color32) {
    match dev.state {
        BatteryState::Charging => ("Carregando".into(), Color32::from_rgb(0x38, 0xBD, 0xF8)),
        BatteryState::Full => ("Carga completa".into(), p.accent),
        BatteryState::Discharging => {
            let l = dev.battery.unwrap_or(0);
            if l <= 15 {
                ("Bateria crítica".into(), p.danger)
            } else if l <= 35 {
                ("Bateria baixa".into(), Color32::from_rgb(0xFB, 0xBF, 0x24))
            } else {
                ("Conectado".into(), p.accent)
            }
        }
        BatteryState::Unavailable => ("Sem leitura".into(), p.muted),
    }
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

fn empty_list(ui: &mut egui::Ui, p: &Palette) {
    ui.add_space(20.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new("Nenhum dispositivo").size(12.5).color(p.muted));
        ui.add_space(4.0);
        ui.label(
            RichText::new("Conecte um headset ou ligue o Bluetooth.\nAtive a demonstração em ⚙.")
                .size(10.5)
                .color(p.muted),
        );
    });
}

fn empty_central(ui: &mut egui::Ui, p: &Palette) {
    let h = ui.available_height();
    ui.allocate_ui(Vec2::new(ui.available_width(), h * 0.7), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(h * 0.22);
            let (r, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
            ui::glyph(ui.painter(), r, crate::model::Glyph::Headset, p.muted);
            ui.add_space(12.0);
            ui.label(RichText::new("Selecione um dispositivo").size(16.0).color(p.text));
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "PULSE 3D CONTROL reúne a bateria e os controles do seu headset em um só lugar.",
                )
                .size(11.5)
                .color(p.muted),
            );
        });
    });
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

