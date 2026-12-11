//! Modelo de domínio: dispositivos, bateria, capacidades e controles.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Connection {
    Usb,
    Bluetooth,
    Wireless,
    Unknown,
}

impl Connection {
    pub fn label(self) -> &'static str {
        match self {
            Connection::Usb => "USB",
            Connection::Bluetooth => "Bluetooth",
            Connection::Wireless => "Sem fio",
            Connection::Unknown => "—",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BatteryState {
    Charging,
    Discharging,
    Full,
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Caps {
    pub battery: bool,
    pub sidetone: bool,
    pub lights: bool,
    pub chatmix: bool,
    pub inactive_time: bool,
    pub equalizer: bool,
    pub mic_led: bool,
    pub voice_prompts: bool,
}

impl Caps {
    pub fn any_control(&self) -> bool {
        self.sidetone || self.lights || self.chatmix || self.inactive_time || self.equalizer
    }
}

#[derive(Clone, Debug, Default)]
pub struct Controls {
    pub sidetone: u8,
    /// 0 = só jogo, 128 = só chat
    pub chatmix: u8,
    pub lights_on: bool,
    pub inactive_minutes: u32,
    pub eq_preset: String,
}

#[derive(Clone, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub connection: Connection,
    pub battery: Option<u8>,
    pub state: BatteryState,
    pub caps: Caps,
    pub controls: Controls,
    pub note: Option<String>,
    /// Vem de headsetcontrol (permite comandos) ou é só leitura.
    pub controllable: bool,
    /// Valor da bateria formatado quando vem de propriedade do sistema.
    pub detail: Option<String>,
    /// Volume geral e do chat lidos ao vivo do dongle (0-100).
    pub volume: Option<u8>,
    pub chat: Option<u8>,
}

impl Device {
    pub fn accent(&self) -> egui::Color32 {
        battery_color(self.battery, self.state)
    }

    pub fn battery_label(&self) -> String {
        match (self.battery, self.state) {
            (Some(level), _) => format!("{level}%"),
            (None, BatteryState::Charging) => "carregando".into(),
            (None, _) => "—".into(),
        }
    }
}

pub fn battery_color(level: Option<u8>, state: BatteryState) -> egui::Color32 {
    if state == BatteryState::Charging {
        return egui::Color32::from_rgb(0x38, 0xBD, 0xF8);
    }
    match level {
        Some(l) if l <= 15 => egui::Color32::from_rgb(0xF8, 0x71, 0x71),
        Some(l) if l <= 35 => egui::Color32::from_rgb(0xFB, 0xBF, 0x24),
        Some(_) => egui::Color32::from_rgb(0x34, 0xD3, 0x99),
        None => egui::Color32::from_rgb(0x64, 0x6E, 0x84),
    }
}

/// Ícone (glifo) por família, desenhado com primitivas simples.
pub fn device_glyph(name: &str) -> Glyph {
    let n = name.to_lowercase();
    if n.contains("pulse") || n.contains("headset") || n.contains("inzone") || n.contains("arctis") {
        Glyph::Headset
    } else if n.contains("mouse") || n.contains("g502") || n.contains("superstrike") {
        Glyph::Mouse
    } else if n.contains("keyboard") || n.contains("k70") || n.contains("apex") {
        Glyph::Keyboard
    } else if n.contains("controller") || n.contains("dualsense") || n.contains("xbox") {
        Glyph::Gamepad
    } else if n.contains("buds") || n.contains("earbud") {
        Glyph::Buds
    } else {
        Glyph::Device
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Glyph {
    Headset,
    Mouse,
    Keyboard,
    Gamepad,
    Buds,
    Device,
}
