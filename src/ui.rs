//! Camada visual: paleta, widgets desenhados à mão.

use crate::model::{battery_color, BatteryState};
use crate::model::Glyph;
use egui::{
    Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, Response, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub card_active: Color32,
    pub stroke: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub violet: Color32,
    pub cyan: Color32,
    pub green: Color32,
    pub pink: Color32,
    pub danger: Color32,
}

pub fn dark() -> Palette {
    Palette {
        bg: Color32::from_rgb(0x08, 0x0A, 0x0F),
        panel: Color32::from_rgb(0x0D, 0x11, 0x18),
        card: Color32::from_rgb(0x17, 0x1C, 0x27),
        card_hover: Color32::from_rgb(0x1A, 0x1F, 0x2C),
        card_active: Color32::from_rgb(0x0F, 0x25, 0x42),
        stroke: Color32::from_rgb(0x2C, 0x34, 0x46),
        text: Color32::from_rgb(0xFA, 0xFB, 0xFF),
        muted: Color32::from_rgb(0x9B, 0xA4, 0xBA),
        accent: Color32::from_rgb(0x00, 0x70, 0xD1),
        accent_soft: Color32::from_rgb(0x0B, 0x2A, 0x4A),
        violet: Color32::from_rgb(0xA8, 0x55, 0xF7),
        danger: Color32::from_rgb(0xF8, 0x71, 0x71),
        cyan: Color32::from_rgb(0x22, 0xD3, 0xEE),
        green: Color32::from_rgb(0x2E, 0xCC, 0x71),
        pink: Color32::from_rgb(0xE8, 0x43, 0x93),
    }
}

pub fn light() -> Palette {
    Palette {
        bg: Color32::from_rgb(0xF4, 0xF6, 0xFA),
        panel: Color32::from_rgb(0xEC, 0xEF, 0xF5),
        card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
        card_hover: Color32::from_rgb(0xF7, 0xF9, 0xFC),
        card_active: Color32::from_rgb(0xE6, 0xF1, 0xFD),
        stroke: Color32::from_rgb(0xD8, 0xDE, 0xE8),
        text: Color32::from_rgb(0x0F, 0x14, 0x1C),
        muted: Color32::from_rgb(0x5D, 0x67, 0x7A),
        accent: Color32::from_rgb(0x00, 0x70, 0xD1),
        accent_soft: Color32::from_rgb(0xE3, 0xF0, 0xFD),
        violet: Color32::from_rgb(0x8B, 0x3D, 0xE8),
        danger: Color32::from_rgb(0xDC, 0x26, 0x26),
        cyan: Color32::from_rgb(0x06, 0x8C, 0xA8),
        green: Color32::from_rgb(0x1E, 0xA8, 0x5B),
        pink: Color32::from_rgb(0xC2, 0x2A, 0x77),
    }
}

pub fn apply_style(ctx: &egui::Context, p: &Palette) {
    ctx.all_styles_mut(|style| {
        style.visuals.dark_mode = p.bg.r() < 128;
        style.visuals.panel_fill = p.bg;
        style.visuals.window_fill = p.bg;
        style.visuals.extreme_bg_color = p.panel;
        style.visuals.faint_bg_color = p.card;
        style.visuals.override_text_color = Some(p.text);
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.stroke);
        style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.stroke);
        style.visuals.selection.bg_fill = p.accent_soft;
        style.visuals.selection.stroke = Stroke::new(1.0, p.accent);
        style.spacing.item_spacing = Vec2::new(12.0, 14.0);
        style.spacing.button_padding = Vec2::new(12.0, 7.0);
    });
}

// ------------------------------------------------------------------ widgets

pub fn paint_ring(
    painter: &egui::Painter,
    rect: Rect,
    thickness: f32,
    level: Option<u8>,
    color: Color32,
    p: &Palette,
    center_text: Option<String>,
    sub_text: Option<String>,
) {
    let c = rect.center();
    let radius = rect.width().min(rect.height()) / 2.0 - thickness / 2.0 - 1.0;
    let steps = 180usize;

    // halo suave atrás do anel (toque macOS)
    for (k, a) in [(1.9f32, 6u8), (1.5, 8), (1.22, 10)] {
        painter.circle_filled(
            c,
            radius * k,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a),
        );
    }

    for i in 0..steps {
        let a = i as f32 / steps as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let pos = c + Vec2::angled(a) * radius;
        painter.circle_filled(pos, thickness / 2.0, p.stroke);
    }

    let pct = level.map(|l| l as f32 / 100.0).unwrap_or(0.0).clamp(0.0, 1.0);
    let filled = (steps as f32 * pct).round() as usize;
    for i in 0..filled {
        let a = i as f32 / steps as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let pos = c + Vec2::angled(a) * radius;
        painter.circle_filled(pos, thickness / 2.0, color);
    }
    if filled > 0 && filled < steps {
        let a = filled as f32 / steps as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let pos = c + Vec2::angled(a) * radius;
        let glow = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 40);
        painter.circle_filled(pos, thickness * 1.7, glow);
    }

    if let Some(t) = center_text {
        let numeric = t.chars().any(|c| c.is_ascii_digit());
        let size = if numeric {
            (rect.width() * 0.24).clamp(13.0, 28.0)
        } else {
            (rect.width() * 0.12).clamp(9.0, 13.0)
        };
        painter.text(
            c + Vec2::new(0.0, if sub_text.is_some() { -7.0 } else { 0.0 }),
            Align2::CENTER_CENTER,
            t,
            FontId::proportional(size),
            p.text,
        );
    }
    if let Some(s) = sub_text {
        painter.text(
            c + Vec2::new(0.0, rect.height() * 0.15),
            Align2::CENTER_CENTER,
            s,
            FontId::proportional(10.5),
            p.muted,
        );
    }
}

pub fn ring(
    ui: &mut Ui,
    size: f32,
    thickness: f32,
    level: Option<u8>,
    color: Color32,
    p: &Palette,
    center_text: Option<String>,
    sub_text: Option<String>,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_ring(ui.painter(), rect, thickness, level, color, p, center_text, sub_text);
    resp
}

pub fn toggle(ui: &mut Ui, value: &mut bool, p: &Palette) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *value, 0.13);
    let bg = mix(p.stroke, p.accent, t);
    ui.painter().rect_filled(rect, CornerRadius::same(12), bg);
    let knob_x = egui::lerp((rect.left() + 13.0)..=(rect.right() - 13.0), t);
    let kn = Pos2::new(knob_x, rect.center().y);
    ui.painter()
        .circle_filled(kn, 9.5, Color32::from_rgb(0x0B, 0x0E, 0x14));
    ui.painter().circle_filled(kn, 7.5, Color32::WHITE);
    resp
}

pub fn slider(ui: &mut Ui, value: &mut u8, max: u8, p: &Palette, enabled: bool) -> Response {
    let width = ui.available_width();
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::click_and_drag());

    if enabled && (resp.dragged() || resp.clicked()) {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            let new = (t * max as f32).round() as u8;
            if new != *value {
                *value = new;
                resp.mark_changed();
            }
        }
    }

    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 6.0));
    let track_color = if enabled {
        p.stroke
    } else {
        p.stroke.gamma_multiply(0.5)
    };
    ui.painter().rect_filled(track, CornerRadius::same(3), track_color);

    let t = *value as f32 / max.max(1) as f32;
    let fill = Rect::from_min_size(track.min, Vec2::new(track.width() * t, track.height()));
    let accent = if enabled { p.accent } else { p.muted };
    ui.painter().rect_filled(fill, CornerRadius::same(3), accent);

    let knob = Pos2::new(track.left() + track.width() * t, rect.center().y);
    let hover = resp.hovered() && enabled;
    ui.painter()
        .circle_filled(knob, if hover { 9.5 } else { 8.0 }, accent);
    ui.painter()
        .circle_filled(knob, if hover { 7.5 } else { 6.5 }, p.bg);
    ui.painter()
        .circle_filled(knob, if hover { 3.6 } else { 3.0 }, accent);
    resp
}

pub fn chip(ui: &mut Ui, text: &str, color: Color32, bg: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(11.0), color);
    let size = Vec2::new(galley.size().x + 16.0, 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), bg);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

pub fn battery_chip(ui: &mut Ui, level: Option<u8>, p: &Palette) {
    let color = battery_color(level, BatteryState::Discharging);
    let text = level.map(|l| format!("{l}%")).unwrap_or_else(|| "—".into());
    chip(ui, &text, color, color.gamma_multiply(0.16));
}

/// Relevo que segue os cantos: metade de cima clara, metade de baixo escura,
/// mais uma sombra interna em anéis concêntricos.
pub fn bevel(painter: &egui::Painter, rect: Rect, radius: u8, p: &Palette) {
    let center_y = rect.center().y;
    let top_clip = Rect::from_min_max(rect.min, egui::pos2(rect.right(), center_y));
    let bottom_clip = Rect::from_min_max(egui::pos2(rect.left(), center_y), rect.max);

    let inner = rect.shrink(1.5);
    let r = CornerRadius::same(radius.saturating_sub(1));
    painter.with_clip_rect(top_clip).rect_stroke(
        inner,
        r,
        Stroke::new(3.0, Color32::from_white_alpha(46)),
        egui::StrokeKind::Inside,
    );
    painter.with_clip_rect(bottom_clip).rect_stroke(
        inner,
        r,
        Stroke::new(3.0, Color32::from_black_alpha(150)),
        egui::StrokeKind::Inside,
    );

    // sombra interna acompanhando o contorno
    for i in 0..10 {
        let k = i as f32 / 10.0;
        let a = (40.0 * (1.0 - k)) as u8;
        painter.rect_stroke(
            rect.shrink(3.0 + i as f32),
            CornerRadius::same(radius.saturating_sub(2)),
            Stroke::new(1.0, Color32::from_black_alpha(a)),
            egui::StrokeKind::Inside,
        );
    }
}

pub fn card<R>(ui: &mut Ui, p: &Palette, fill: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, p.stroke))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(16))
        .shadow(egui::epaint::Shadow {
            offset: [0, 5],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(130),
        });
    let inner = frame.show(ui, add);
    let r = inner.response.rect;

    bevel(ui.painter(), r, 6, p);
    inner.inner
}

/// Botão estilo semáforo do macOS.
pub fn traffic_light(ui: &mut Ui, color: Color32, hovered_hint: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::click());
    let c = if resp.hovered() {
        color
    } else {
        color.gamma_multiply(0.55)
    };
    ui.painter().circle_filled(rect.center(), 6.0, c);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(hovered_hint)
}

/// Cabeçalho de painel: rótulo minúsculo + fio de 1 px (estilo Photoshop).
pub fn panel_header(ui: &mut Ui, text: &str, p: &Palette) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(9.5)
            .color(p.muted)
            .extra_letter_spacing(1.6),
    );
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, p.stroke);
    ui.add_space(6.0);
}

/// Aba ativa (como Layers/Channels/Paths).
pub fn tab(ui: &mut Ui, text: &str, active: bool, p: &Palette) {
    let galley = ui.painter().layout_no_wrap(
        text.to_uppercase(),
        FontId::proportional(10.0),
        if active { p.text } else { p.muted },
    );
    let w = galley.size().x + 22.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
    if active {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - 2.0),
                Vec2::new(rect.width(), 2.0),
            ),
            CornerRadius::ZERO,
            p.cyan,
        );
    }
    ui.painter().galley(
        egui::pos2(rect.left() + 11.0, rect.center().y - galley.size().y / 2.0),
        galley,
        if active { p.text } else { p.muted },
    );
}

pub fn label_small(ui: &mut Ui, text: &str, p: &Palette) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.5)
            .color(p.muted)
            .extra_letter_spacing(1.4),
    );
}

pub fn glyph(painter: &egui::Painter, rect: Rect, kind: Glyph, color: Color32) {
    let r = rect.width().min(rect.height()) * 0.5;
    let c = rect.center();
    let s = Stroke::new(1.6, color);
    match kind {
        Glyph::Headset => {
            painter.circle_stroke(c + Vec2::new(0.0, -r * 0.12), r * 0.55, s);
            for dx in [-0.58f32, 0.58] {
                painter.rect_filled(
                    Rect::from_center_size(
                        c + Vec2::new(r * dx, r * 0.12),
                        Vec2::new(r * 0.24, r * 0.6),
                    ),
                    CornerRadius::same(2),
                    color,
                );
            }
        }
        Glyph::Mouse => {
            let body = Rect::from_center_size(c, Vec2::new(r * 0.9, r * 1.35));
            painter.rect_stroke(body, CornerRadius::same(7), s, StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(c.x, body.top() + 2.0),
                    Pos2::new(c.x, body.top() + r * 0.45),
                ],
                Stroke::new(1.4, color),
            );
        }
        Glyph::Keyboard => {
            let body = Rect::from_center_size(c, Vec2::new(r * 1.5, r * 0.8));
            painter.rect_stroke(body, CornerRadius::same(3), s, StrokeKind::Inside);
            for i in 0..4 {
                let x = body.left() + 5.0 + i as f32 * (body.width() - 10.0) / 3.5;
                painter.circle_filled(Pos2::new(x, c.y), 1.3, color);
            }
        }
        Glyph::Gamepad => {
            let body = Rect::from_center_size(c, Vec2::new(r * 1.5, r * 0.85));
            painter.rect_stroke(body, CornerRadius::same(8), s, StrokeKind::Inside);
            painter.circle_filled(c + Vec2::new(-r * 0.4, 0.0), 2.0, color);
            painter.circle_filled(c + Vec2::new(r * 0.4, 0.0), 2.0, color);
        }
        Glyph::Buds => {
            painter.circle_stroke(c + Vec2::new(-r * 0.32, 0.0), r * 0.3, s);
            painter.circle_stroke(c + Vec2::new(r * 0.32, 0.0), r * 0.3, s);
        }
        Glyph::Device => {
            let body = Rect::from_center_size(c, Vec2::new(r * 1.0, r * 1.4));
            painter.rect_stroke(body, CornerRadius::same(5), s, StrokeKind::Inside);
        }
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
    )
}
