use super::toolbar_divider;
use crate::gui::theme::ThemeConfig;
use crate::gui::types::TransportState;
use crate::gui::visual_fx as fx;
use eframe::egui::{self, Frame, Margin, Pos2, Rect, Rounding, Stroke, Vec2};

fn draw_vu_meter(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    state: &mut TransportState,
    _is_playing: bool,
) {
    let (vu_rect, _) = ui.allocate_exact_size(Vec2::new(76.0, 20.0), egui::Sense::hover());
    let painter = ui.painter_at(vu_rect);

    let palette = fx::MeterPalette {
        low: theme.meter_c32(),
        mid: theme.warning_c32(),
        high: theme.danger_c32(),
        off: theme.c32_alpha(theme.grid_line_sub, 0.24),
    };
    let bar_h = 5.5;
    for (ch_idx, (level, peak, label)) in [
        (state.vu_level_l, state.vu_peak_l, "L"),
        (state.vu_level_r, state.vu_peak_r, "R"),
    ]
    .iter()
    .enumerate()
    {
        let bar_y = vu_rect.min.y + 3.0 + ch_idx as f32 * (bar_h + 3.0);
        painter.text(
            Pos2::new(vu_rect.min.x + 2.0, bar_y + bar_h * 0.5),
            egui::Align2::LEFT_CENTER,
            *label,
            egui::FontId::monospace(8.0),
            theme.text_muted_c32(),
        );
        let bar = Rect::from_min_size(
            Pos2::new(vu_rect.min.x + 11.0, bar_y),
            Vec2::new(vu_rect.width() - 13.0, bar_h),
        );
        fx::paint_led_meter(&painter, bar, *level, *peak, &palette);
    }
}

/// Compact oscilloscope of the audio that just played.
fn draw_live_scope(ui: &mut egui::Ui, theme: &ThemeConfig, state: &TransportState) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(66.0, 20.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    // Faint vertical graticule.
    for i in 1..4 {
        let x = egui::lerp(rect.left()..=rect.right(), i as f32 / 4.0);
        painter.line_segment(
            [
                Pos2::new(x, rect.top() + 2.0),
                Pos2::new(x, rect.bottom() - 2.0),
            ],
            Stroke::new(0.5_f32, theme.c32_alpha(theme.grid_line_sub, 0.22)),
        );
    }
    let peak = state
        .scope
        .iter()
        .map(|(min, max)| min.abs().max(max.abs()))
        .fold(0.0f32, f32::max);
    let gain = if peak > 1e-4 {
        (0.9 / peak).clamp(1.0, 4.0)
    } else {
        1.0
    };
    fx::paint_scope(
        &painter,
        rect.shrink2(Vec2::new(1.5, 1.5)),
        &state.scope,
        theme.waveform_c32(),
        gain,
    );
    response.on_hover_text("Osciloscópio · 1,6 s / Scope · 1.6 s");
}

/// Recessed DAW console capsule housing the live oscilloscope and stereo VU meter.
pub(super) fn draw_monitor_capsule(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    state: &mut TransportState,
    is_playing: bool,
) {
    Frame::none()
        .fill(theme.c32_alpha(theme.bg_canvas, 0.92))
        .rounding(Rounding::same(6.0))
        .stroke(Stroke::new(
            0.7_f32,
            theme.c32_alpha(theme.grid_line_sub, 0.50),
        ))
        .inner_margin(Margin::symmetric(6.0, 2.0))
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                draw_live_scope(ui, theme, state);
                toolbar_divider(ui, theme, 16.0);
                draw_vu_meter(ui, theme, state, is_playing);
            });
        });
}
