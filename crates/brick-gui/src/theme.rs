use std::ops::RangeInclusive;
use std::path::Path;

use brick_core::FitProfile;
use eframe::egui::{
    self, Color32, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2, Rect,
    Rounding, Sense, Stroke, TextStyle, Vec2,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StudioTheme {
    Light,
    Dark,
}

impl StudioTheme {
    pub fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontPreset {
    SegoeCrisp,
    SegoeBold,
    CompactDefault,
}

impl FontPreset {
    pub const ALL: [Self; 3] = [Self::SegoeCrisp, Self::SegoeBold, Self::CompactDefault];

    pub fn label(self) -> &'static str {
        match self {
            Self::SegoeCrisp => "Segoe UI Crisp (14px)",
            Self::SegoeBold => "Segoe UI Bold (15px)",
            Self::CompactDefault => "Compact Default (13px)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub theme: StudioTheme,
    pub font_preset: FontPreset,
    pub show_fit_pane: bool,
    pub show_manual_fit: bool,
    pub show_advanced_fit: bool,
    pub show_profiles_section: bool,
    pub active_fit_profile: Option<FitProfile>,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: StudioTheme::Light,
            font_preset: FontPreset::SegoeCrisp,
            show_fit_pane: false,
            show_manual_fit: false,
            show_advanced_fit: false,
            show_profiles_section: false,
            active_fit_profile: None,
        }
    }
}

impl UiSettings {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

/// BrickForge accent palette (warm Bricklo-inspired terracotta/orange, LEGO yellow, and crisp blue).
pub const ACCENT_ORANGE: Color32 = Color32::from_rgb(232, 93, 42);
pub const ACCENT_ORANGE_HOVER: Color32 = Color32::from_rgb(210, 74, 26);
pub const LEGO_YELLOW: Color32 = Color32::from_rgb(238, 198, 52);
pub const LEGO_YELLOW_BORDER: Color32 = Color32::from_rgb(204, 162, 24);
pub const TOGGLE_BLUE: Color32 = Color32::from_rgb(37, 99, 235);

/// Loads Windows Segoe UI system fonts (when selected & available) into egui.
pub fn apply_studio_fonts(ctx: &egui::Context, preset: FontPreset) {
    let mut fonts = FontDefinitions::default();

    let candidate_paths: &[&str] = match preset {
        FontPreset::SegoeCrisp => &[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\seguisb.ttf",
        ],
        FontPreset::SegoeBold => &[
            r"C:\Windows\Fonts\seguisb.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ],
        FontPreset::CompactDefault => &[],
    };

    for path in candidate_paths {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("studio_ui".to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "studio_ui".to_owned());
            break;
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_studio_theme(ctx: &egui::Context, theme: StudioTheme, font_preset: FontPreset) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(10.0, 4.5);
    style.spacing.interact_size = Vec2::new(36.0, 28.0);
    style.spacing.window_margin = Margin::same(12.0);
    style.spacing.combo_height = 280.0;

    let (body_sz, btn_sz, head_sz, small_sz) = match font_preset {
        FontPreset::SegoeCrisp => (14.0, 13.5, 20.0, 12.0),
        FontPreset::SegoeBold => (15.0, 14.5, 21.0, 12.5),
        FontPreset::CompactDefault => (13.0, 13.0, 18.0, 11.5),
    };
    style.text_styles.insert(
        TextStyle::Body,
        FontId::new(body_sz, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(btn_sz, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(head_sz, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(small_sz, FontFamily::Proportional),
    );

    let mut visuals = match theme {
        StudioTheme::Light => {
            let mut v = egui::Visuals::light();
            v.panel_fill = Color32::from_rgb(244, 246, 250);
            v.window_fill = Color32::from_rgb(255, 255, 255);
            v.faint_bg_color = Color32::from_rgb(237, 240, 246);
            v.extreme_bg_color = Color32::from_rgb(255, 255, 255);
            v.override_text_color = Some(Color32::from_rgb(22, 28, 40));
            v.widgets.noninteractive.bg_fill = Color32::from_rgb(255, 255, 255);
            v.widgets.noninteractive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(218, 224, 235));
            // Distinct elevated secondary buttons so clickable controls stand out clearly
            v.widgets.inactive.bg_fill = Color32::from_rgb(255, 255, 255);
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(255, 255, 255);
            v.widgets.inactive.bg_stroke = Stroke::new(1.2_f32, Color32::from_rgb(192, 202, 218));
            v.widgets.hovered.bg_fill = Color32::from_rgb(238, 243, 252);
            v.widgets.hovered.weak_bg_fill = Color32::from_rgb(238, 243, 252);
            v.widgets.hovered.bg_stroke = Stroke::new(1.5_f32, ACCENT_ORANGE);
            v.widgets.active.bg_fill = Color32::from_rgb(253, 235, 228);
            v.widgets.active.bg_stroke = Stroke::new(1.5_f32, ACCENT_ORANGE);
            v.selection.bg_fill = Color32::from_rgb(253, 232, 224);
            v.selection.stroke = Stroke::new(1.2_f32, ACCENT_ORANGE);
            v.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(206, 214, 228));
            v
        }
        StudioTheme::Dark => {
            let mut v = egui::Visuals::dark();
            v.panel_fill = Color32::from_rgb(19, 23, 32);
            v.window_fill = Color32::from_rgb(27, 33, 46);
            v.faint_bg_color = Color32::from_rgb(24, 30, 42);
            v.extreme_bg_color = Color32::from_rgb(15, 19, 27);
            v.override_text_color = Some(Color32::from_rgb(236, 240, 248));
            v.widgets.noninteractive.bg_fill = Color32::from_rgb(28, 34, 48);
            v.widgets.noninteractive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(48, 59, 80));
            // Distinct elevated secondary buttons in Dark mode
            v.widgets.inactive.bg_fill = Color32::from_rgb(38, 47, 66);
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(35, 43, 60);
            v.widgets.inactive.bg_stroke = Stroke::new(1.2_f32, Color32::from_rgb(76, 92, 122));
            v.widgets.hovered.bg_fill = Color32::from_rgb(48, 60, 84);
            v.widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 60, 84);
            v.widgets.hovered.bg_stroke = Stroke::new(1.5_f32, ACCENT_ORANGE);
            v.widgets.active.bg_fill = Color32::from_rgb(72, 44, 36);
            v.widgets.active.bg_stroke = Stroke::new(1.5_f32, ACCENT_ORANGE);
            v.selection.bg_fill = Color32::from_rgb(80, 46, 34);
            v.selection.stroke = Stroke::new(1.2_f32, ACCENT_ORANGE);
            v.window_stroke = Stroke::new(1.0_f32, Color32::from_rgb(60, 72, 96));
            v
        }
    };

    visuals.interact_cursor = Some(CursorIcon::PointingHand);

    // Keep widget rounding at 3.5px so checkboxes stay clearly square (not circular)
    // while buttons and inputs remain crisp and modern.
    let ctrl_r = Rounding::same(3.5);
    visuals.widgets.noninteractive.rounding = Rounding::same(4.0);
    visuals.widgets.inactive.rounding = ctrl_r;
    visuals.widgets.hovered.rounding = ctrl_r;
    visuals.widgets.active.rounding = ctrl_r;
    visuals.widgets.open.rounding = ctrl_r;
    visuals.window_rounding = Rounding::same(10.0);

    style.visuals = visuals;
    ctx.set_style(style);
}

pub fn card_frame(theme: StudioTheme) -> egui::Frame {
    let (fill, stroke) = match theme {
        StudioTheme::Light => (
            Color32::from_rgb(255, 255, 255),
            Stroke::new(1.0_f32, Color32::from_rgb(220, 226, 236)),
        ),
        StudioTheme::Dark => (
            Color32::from_rgb(28, 34, 48),
            Stroke::new(1.0_f32, Color32::from_rgb(48, 59, 80)),
        ),
    };
    egui::Frame::none()
        .fill(fill)
        .stroke(stroke)
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(10.0))
}

/// Flat, borderless static info chip (visually distinct from clickable buttons/pills).
pub fn stat_pill(ui: &mut egui::Ui, theme: StudioTheme, text: &str) {
    let (fill, text_col) = match theme {
        StudioTheme::Light => (
            Color32::from_rgb(235, 239, 246),
            Color32::from_rgb(56, 66, 84),
        ),
        StudioTheme::Dark => (
            Color32::from_rgb(34, 41, 56),
            Color32::from_rgb(196, 206, 224),
        ),
    };
    let font_id = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_id, text_col);
    let desired = Vec2::new(galley.size().x + 20.0, 24.0);
    let (rect, _resp) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(12.0), fill);
    let text_pos = Pos2::new(
        rect.left() + 10.0,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, text_col);
}

/// Elevated bordered clickable pill with a crisp vector dropdown arrow (no missing Unicode glyphs).
pub fn clickable_stat_pill(
    ui: &mut egui::Ui,
    theme: StudioTheme,
    text: &str,
    highlighted: bool,
) -> egui::Response {
    let (fill, stroke, text_col) = match (theme, highlighted) {
        (StudioTheme::Light, true) => (
            Color32::from_rgb(253, 234, 226),
            Stroke::new(1.4_f32, ACCENT_ORANGE),
            Color32::from_rgb(176, 52, 16),
        ),
        (StudioTheme::Dark, true) => (
            Color32::from_rgb(82, 44, 32),
            Stroke::new(1.4_f32, ACCENT_ORANGE),
            Color32::from_rgb(255, 214, 194),
        ),
        (StudioTheme::Light, false) => (
            Color32::from_rgb(232, 240, 254),
            Stroke::new(1.3_f32, Color32::from_rgb(96, 146, 224)),
            Color32::from_rgb(24, 64, 132),
        ),
        (StudioTheme::Dark, false) => (
            Color32::from_rgb(38, 54, 84),
            Stroke::new(1.3_f32, Color32::from_rgb(96, 140, 212)),
            Color32::from_rgb(212, 230, 255),
        ),
    };

    let font_id = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_id, text_col);
    let desired = Vec2::new(galley.size().x + 32.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let draw_fill = if resp.hovered() {
        egui::Color32::from_rgba_unmultiplied(
            fill.r().saturating_add(12),
            fill.g().saturating_add(12),
            fill.b().saturating_add(12),
            255,
        )
    } else {
        fill
    };
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(12.0), draw_fill);
    painter.rect_stroke(rect, Rounding::same(12.0), stroke);
    let text_pos = Pos2::new(
        rect.left() + 10.0,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, text_col);

    // Crisp vector down-arrow on right
    let cx = rect.right() - 12.0;
    let cy = rect.center().y;
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(cx - 4.0, cy - 2.0),
            Pos2::new(cx + 4.0, cy - 2.0),
            Pos2::new(cx, cy + 3.0),
        ],
        text_col,
        Stroke::NONE,
    ));
    resp
}

pub fn primary_cta_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .strong()
            .color(Color32::WHITE)
            .size(13.5),
    )
    .fill(ACCENT_ORANGE)
    .stroke(Stroke::new(1.0_f32, ACCENT_ORANGE_HOVER))
    .rounding(Rounding::same(6.0))
    .min_size(Vec2::new(0.0, 28.0));
    ui.add(btn)
}

/// Crisp vector collapse/expand arrow button (points right when collapsed, down when expanded).
pub fn chevron_button(ui: &mut egui::Ui, expanded: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
    let hovered = resp.hovered();
    let bg = if hovered {
        ui.visuals().widgets.hovered.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let fg = ui.visuals().text_color();
    let painter = ui.painter();
    if hovered {
        painter.rect_filled(rect, Rounding::same(4.0), bg);
    }
    let c = rect.center();
    let pts = if expanded {
        // Down-pointing arrow
        vec![
            Pos2::new(c.x - 4.5, c.y - 2.5),
            Pos2::new(c.x + 4.5, c.y - 2.5),
            Pos2::new(c.x, c.y + 3.5),
        ]
    } else {
        // Right-pointing arrow
        vec![
            Pos2::new(c.x - 2.5, c.y - 4.5),
            Pos2::new(c.x + 3.5, c.y),
            Pos2::new(c.x - 2.5, c.y + 4.5),
        ]
    };
    painter.add(egui::Shape::convex_polygon(pts, fg, Stroke::NONE));
    resp
}

/// Vector Lightbulb / Crescent-Moon icon button for toggling Light/Dark theme.
pub fn theme_icon_button(ui: &mut egui::Ui, theme: StudioTheme) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(30.0, 28.0), Sense::click());
    let hovered = resp.hovered();
    let (bg, border) = if hovered {
        (
            ui.visuals().widgets.hovered.bg_fill,
            ui.visuals().widgets.hovered.bg_stroke,
        )
    } else {
        (
            ui.visuals().widgets.inactive.bg_fill,
            ui.visuals().widgets.inactive.bg_stroke,
        )
    };
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(6.0), bg);
    painter.rect_stroke(rect, Rounding::same(6.0), border);

    let c = rect.center();
    match theme {
        // In Dark mode, show warm lightbulb icon (click to switch to Light)
        StudioTheme::Dark => {
            let bulb_col = Color32::from_rgb(248, 206, 70);
            let bulb_c = Pos2::new(c.x, c.y - 2.0);
            painter.circle_filled(bulb_c, 5.2, bulb_col);
            // Screw base
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(c.x, c.y + 5.5), Vec2::new(5.0, 3.0)),
                Rounding::same(1.0),
                Color32::from_rgb(190, 198, 212),
            );
            // Tiny light rays
            for &(dx, dy) in &[
                (0.0, -9.0),
                (-7.5, -5.0),
                (7.5, -5.0),
                (-8.5, 1.0),
                (8.5, 1.0),
            ] {
                let p0 = Pos2::new(bulb_c.x + dx * 0.72, bulb_c.y + dy * 0.72);
                let p1 = Pos2::new(bulb_c.x + dx, bulb_c.y + dy);
                painter.line_segment([p0, p1], Stroke::new(1.3_f32, bulb_col));
            }
        }
        // In Light mode, show crisp crescent moon icon (click to switch to Dark)
        StudioTheme::Light => {
            let moon_col = Color32::from_rgb(56, 72, 108);
            painter.circle_filled(c, 6.5, moon_col);
            painter.circle_filled(Pos2::new(c.x + 3.2, c.y - 2.4), 5.6, bg);
        }
    }
    resp
}

/// Bricklo-inspired yellow LEGO-brick `Calibrate` CTA button with subtle top stud bumps.
pub fn yellow_calibrate_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let desired = Vec2::new(104.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered {
        Color32::from_rgb(246, 208, 66)
    } else {
        LEGO_YELLOW
    };
    let painter = ui.painter();
    let body_rect = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + 3.0), rect.max);

    // Subtle top LEGO brick studs
    for stud_x in [rect.left() + 14.0, rect.left() + 34.0] {
        let stud_rect = Rect::from_min_size(Pos2::new(stud_x, rect.top()), Vec2::new(12.0, 4.0));
        painter.rect_filled(stud_rect, Rounding::same(1.5), fill);
    }

    painter.rect_filled(body_rect, Rounding::same(7.0), fill);
    painter.rect_stroke(
        body_rect,
        Rounding::same(7.0),
        Stroke::new(1.2_f32, LEGO_YELLOW_BORDER),
    );
    painter.text(
        body_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.5),
        Color32::from_rgb(28, 32, 42),
    );
    resp
}

/// Bricklo-style pill toggle switch (blue when ON, muted slate when OFF).
pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let desired = Vec2::new(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(desired, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }

    let how_on = ui.ctx().animate_bool_responsive(resp.id, *on);
    let off_bg = if ui.visuals().dark_mode {
        Color32::from_rgb(66, 76, 96)
    } else {
        Color32::from_rgb(196, 204, 218)
    };
    let bg = egui::lerp(
        egui::Rgba::from(off_bg)..=egui::Rgba::from(TOGGLE_BLUE),
        how_on,
    );
    let radius = rect.height() * 0.5;
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(radius), Color32::from(bg));

    let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
    let center = Pos2::new(circle_x, rect.center().y);
    painter.circle_filled(center, radius - 3.0, Color32::WHITE);
    if *on {
        painter.circle_stroke(center, radius - 5.5, Stroke::new(1.5_f32, TOGGLE_BLUE));
    }
    resp
}

/// Bricklo-style uppercase section header inside the Fit sidebar (`STUDS`, `AXLES AND PINS`, etc.).
pub fn section_header(ui: &mut egui::Ui, theme: StudioTheme, title: &str) {
    let col = match theme {
        StudioTheme::Light => Color32::from_rgb(100, 112, 132),
        StudioTheme::Dark => Color32::from_rgb(148, 162, 188),
    };
    ui.add_space(6.0);
    ui.label(egui::RichText::new(title).strong().size(11.5).color(col));
    ui.add_space(2.0);
}

/// Bricklo-style colorful fit-zone slider with:
/// - Colored zone dot + bold label
/// - Per-zone `↺` reset-to-default icon button (shown whenever modified from `default_val`)
/// - Rounded value pill (`+0.075 mm` / `-0.040 mm`)
/// - Custom-painted colored track fill from `0.0` to thumb + ringed circular thumb.
pub fn fit_zone_slider(
    ui: &mut egui::Ui,
    theme: StudioTheme,
    label: &str,
    zone_color: Color32,
    value: &mut f32,
    default_val: f32,
    range: RangeInclusive<f32>,
) -> bool {
    let mut changed = false;
    let is_modified = (*value - default_val).abs() > 1e-4;

    // Row 1: [● Zone Name] ............ [↺] [+0.040 mm]
    ui.horizontal(|ui| {
        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter()
            .circle_filled(dot_rect.center(), 4.5, zone_color);
        ui.label(egui::RichText::new(label).strong().size(13.0));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (pill_bg, pill_fg) = match theme {
                StudioTheme::Light => (
                    Color32::from_rgb(237, 241, 248),
                    Color32::from_rgb(26, 33, 48),
                ),
                StudioTheme::Dark => (
                    Color32::from_rgb(38, 46, 64),
                    Color32::from_rgb(232, 238, 248),
                ),
            };
            egui::Frame::none()
                .fill(pill_bg)
                .rounding(Rounding::same(10.0))
                .inner_margin(Margin::symmetric(8.0, 2.0))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("{:+.3} mm", *value))
                            .strong()
                            .size(12.0)
                            .color(pill_fg),
                    );
                });

            if is_modified {
                let reset_btn = egui::Button::new(
                    egui::RichText::new("↺")
                        .strong()
                        .size(13.0)
                        .color(TOGGLE_BLUE),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.2_f32, TOGGLE_BLUE))
                .rounding(Rounding::same(11.0))
                .min_size(Vec2::new(22.0, 22.0));
                if ui
                    .add(reset_btn)
                    .on_hover_text(format!("Reset {} to default ({:+.3} mm)", label, default_val))
                    .clicked()
                {
                    *value = default_val;
                    changed = true;
                }
            }
        });
    });

    // Row 2: Custom colored slider track + ringed thumb
    let min_v = *range.start();
    let max_v = *range.end();
    let track_w = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(track_w, 22.0), Sense::click_and_drag());
    let pad = 9.0;
    let x0 = rect.left() + pad;
    let x1 = rect.right() - pad;
    let span = (x1 - x0).max(1.0);

    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let t = ((pos.x - x0) / span).clamp(0.0, 1.0);
            let raw = min_v + t * (max_v - min_v);
            // Snap to crisp 0.005 mm increments (5 microns)
            let snapped = (raw / 0.005).round() * 0.005;
            let clamped = snapped.clamp(min_v, max_v);
            if (clamped - *value).abs() > 1e-6 {
                *value = clamped;
                changed = true;
            }
        }
    }

    let val_to_x = |v: f32| -> f32 {
        let t = ((v - min_v) / (max_v - min_v).max(1e-6)).clamp(0.0, 1.0);
        x0 + t * span
    };

    let painter = ui.painter();
    let cy = rect.center().y;
    let track_bg = match theme {
        StudioTheme::Light => Color32::from_rgb(224, 229, 238),
        StudioTheme::Dark => Color32::from_rgb(52, 62, 82),
    };
    let track_rect = Rect::from_min_max(Pos2::new(x0, cy - 2.5), Pos2::new(x1, cy + 2.5));
    painter.rect_filled(track_rect, Rounding::same(2.5), track_bg);

    // Colored fill segment from 0.0 (or min_v if 0.0 is outside range) to current thumb
    let anchor_v = 0.0_f32.clamp(min_v, max_v);
    let ax = val_to_x(anchor_v);
    let vx = val_to_x(*value);
    let fill_rect = Rect::from_min_max(
        Pos2::new(ax.min(vx), cy - 3.0),
        Pos2::new(ax.max(vx), cy + 3.0),
    );
    painter.rect_filled(fill_rect, Rounding::same(3.0), zone_color);

    // Subtle default tick mark
    let dx = val_to_x(default_val);
    painter.line_segment(
        [Pos2::new(dx, cy - 5.0), Pos2::new(dx, cy + 5.0)],
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(128, 140, 160, 130)),
    );

    // Ringed circular thumb (colored outer circle + crisp white inner ring + colored center)
    let thumb_center = Pos2::new(vx, cy);
    let thumb_r = if resp.hovered() || resp.dragged() {
        9.5
    } else {
        8.5
    };
    painter.circle_filled(thumb_center, thumb_r, zone_color);
    painter.circle_stroke(
        thumb_center,
        thumb_r - 2.3,
        Stroke::new(1.8_f32, Color32::WHITE),
    );

    ui.add_space(3.0);
    changed
}
