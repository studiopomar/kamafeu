//! Interactive frequency response view for the existing 31-band graphic EQ.
//!
//! This is an egui-native view over the persisted band gains, so projects and
//! the audio processor keep the same EQ format.

use crate::audio::{ISO_31_BAND_FREQS, ISO_31_BAND_LABELS};
use crate::gui::theme::ThemeConfig;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};

const MIN_DB: f32 = -12.0;
const MAX_DB: f32 = 12.0;
const MIN_HZ: f32 = 20.0;
const MAX_HZ: f32 = 20_000.0;

/// Draws the response curve and lets users click or drag individual bands.
pub(crate) fn draw_eq_graph(
    ui: &mut egui::Ui,
    gains: &mut [f32; 31],
    theme: &ThemeConfig,
    height: f32,
) {
    let desired = Vec2::new(ui.available_width().max(240.0), height.max(150.0));
    let (outer, response) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    let plot = Rect::from_min_max(
        Pos2::new(outer.left() + 38.0, outer.top() + 12.0),
        Pos2::new(outer.right() - 10.0, outer.bottom() - 29.0),
    );
    let painter = ui.painter().with_clip_rect(outer);
    let bg = theme.bg_canvas_c32();
    painter.rect_filled(outer, 5.0, bg);
    painter.rect_stroke(outer, 5.0, theme.card_stroke());

    for db in [-12.0_f32, -6.0, 0.0, 6.0, 12.0] {
        let y = db_to_y(plot, db);
        let color = if db == 0.0 {
            theme.text_muted_c32()
        } else {
            theme.grid_line_sub_c32()
        };
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(if db == 0.0 { 1.2_f32 } else { 0.7_f32 }, color),
        );
        painter.text(
            Pos2::new(outer.left() + 31.0, y),
            egui::Align2::RIGHT_CENTER,
            format!("{db:+.0}"),
            egui::FontId::monospace(9.0),
            theme.text_muted_c32(),
        );
    }

    for hz in [
        20.0_f32, 50.0, 100.0, 200.0, 500.0, 1_000.0, 2_000.0, 5_000.0, 10_000.0, 20_000.0,
    ] {
        let x = hz_to_x(plot, hz);
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(0.65_f32, theme.grid_line_sub_c32()),
        );
        let label = match hz as u32 {
            1_000 => "1k".to_string(),
            2_000 => "2k".to_string(),
            5_000 => "5k".to_string(),
            10_000 => "10k".to_string(),
            20_000 => "20k".to_string(),
            _ => format!("{}", hz as u32),
        };
        painter.text(
            Pos2::new(x, plot.bottom() + 13.0),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::monospace(8.5),
            theme.text_muted_c32(),
        );
    }

    let mut curve = Vec::with_capacity(31 * 5);
    for index in 0..30 {
        let start = gains[index].clamp(MIN_DB, MAX_DB);
        let end = gains[index + 1].clamp(MIN_DB, MAX_DB);
        for step in 0..5 {
            let t = step as f32 / 5.0;
            let db = start + (end - start) * t;
            let hz = ISO_31_BAND_FREQS[index]
                * (ISO_31_BAND_FREQS[index + 1] / ISO_31_BAND_FREQS[index]).powf(t);
            curve.push(Pos2::new(hz_to_x(plot, hz), db_to_y(plot, db)));
        }
    }
    curve.push(Pos2::new(
        hz_to_x(plot, MAX_HZ),
        db_to_y(plot, gains[30].clamp(MIN_DB, MAX_DB)),
    ));

    let baseline = db_to_y(plot, 0.0);
    let fill = Color32::from_rgba_unmultiplied(
        theme.accent_c32().r(),
        theme.accent_c32().g(),
        theme.accent_c32().b(),
        24,
    );
    for pair in curve.windows(2) {
        let base_left = Pos2::new(pair[0].x, baseline);
        let base_right = Pos2::new(pair[1].x, baseline);
        painter.add(egui::Shape::convex_polygon(
            vec![pair[0], pair[1], base_right],
            fill,
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![pair[0], base_right, base_left],
            fill,
            Stroke::NONE,
        ));
    }
    painter.add(egui::Shape::line(
        curve,
        Stroke::new(2.0_f32, theme.accent_c32()),
    ));

    let pointer = ui.input(|input| input.pointer.interact_pos());
    let mut nearest: Option<(usize, f32)> = None;
    if let Some(pos) = pointer.filter(|pos| plot.contains(*pos)) {
        for (index, &hz) in ISO_31_BAND_FREQS.iter().enumerate() {
            let x = hz_to_x(plot, hz);
            let distance = (x - pos.x).abs();
            if nearest.map_or(true, |(_, best)| distance < best) {
                nearest = Some((index, distance));
            }
        }
    }

    if response.hovered() {
        if let Some((index, distance)) = nearest {
            if distance <= 24.0 && response.clicked_by(egui::PointerButton::Secondary) {
                gains[index] = 0.0;
            }
            if distance <= 24.0 && (response.dragged() || response.clicked()) {
                if let Some(pos) = pointer {
                    gains[index] = y_to_db(plot, pos.y).clamp(MIN_DB, MAX_DB);
                }
            }
        }
    }

    for (index, &hz) in ISO_31_BAND_FREQS.iter().enumerate() {
        let point = Pos2::new(
            hz_to_x(plot, hz),
            db_to_y(plot, gains[index].clamp(MIN_DB, MAX_DB)),
        );
        let selected = nearest.is_some_and(|(near, distance)| near == index && distance <= 24.0);
        if selected {
            painter.circle_filled(
                point,
                7.0,
                Color32::from_rgba_unmultiplied(
                    theme.accent_c32().r(),
                    theme.accent_c32().g(),
                    theme.accent_c32().b(),
                    48,
                ),
            );
        }
        painter.circle_filled(point, if selected { 4.0 } else { 2.4 }, theme.accent_c32());
    }

    if let Some((index, _distance)) = nearest.filter(|(_, distance)| *distance <= 24.0) {
        response.on_hover_text(format!(
            "{} Hz · {} · {:+.1} dB\nClique ou arraste para ajustar",
            ISO_31_BAND_FREQS[index], ISO_31_BAND_LABELS[index], gains[index]
        ));
    }
}

fn hz_to_x(rect: Rect, hz: f32) -> f32 {
    let normalized = (hz.clamp(MIN_HZ, MAX_HZ) / MIN_HZ).ln() / (MAX_HZ / MIN_HZ).ln();
    rect.left() + normalized * rect.width()
}

fn db_to_y(rect: Rect, db: f32) -> f32 {
    rect.bottom() - (db.clamp(MIN_DB, MAX_DB) - MIN_DB) / (MAX_DB - MIN_DB) * rect.height()
}

fn y_to_db(rect: Rect, y: f32) -> f32 {
    MIN_DB + (rect.bottom() - y) / rect.height() * (MAX_DB - MIN_DB)
}
