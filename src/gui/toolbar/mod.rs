mod meters;
mod piano_roll_header;
mod transport_bar;

pub use piano_roll_header::{draw_piano_roll_header, EnvelopeMenuAction};
pub use transport_bar::{draw_unified_toolbar, ToolbarActions};

use crate::gui::piano_roll::state::PianoRollState;
use crate::gui::theme::ThemeConfig;
use crate::gui::types::AutoScrollMode;
use crate::gui::visual_fx as fx;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Vec2};

/// Duration used for state colour transitions. Follows the global egui
/// animation time, which `app_frame` sets to zero when animations are off.
pub(super) fn transition_time(ui: &egui::Ui) -> f32 {
    ui.style().animation_time.max(0.0) * 1.25
}

/// Subtle vertical hairline separating logical groups in a continuous bar.
pub(super) fn toolbar_divider(ui: &mut egui::Ui, theme: &ThemeConfig, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, height), egui::Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [
            Pos2::new(x, rect.center().y - height * 0.42),
            Pos2::new(x, rect.center().y + height * 0.42),
        ],
        Stroke::new(1.0_f32, theme.c32_alpha(theme.grid_line_sub, 0.42)),
    );
}

/// Smoothly interpolated (fill, stroke, text) for a quiet-at-rest toggle.
pub(super) fn toggle_style(
    ui: &egui::Ui,
    theme: &ThemeConfig,
    id: egui::Id,
    active: bool,
    active_color: Color32,
    active_fill_alpha: f32,
) -> (Color32, Stroke, Color32) {
    let t = ui
        .ctx()
        .animate_bool_with_time(id.with("toggle_anim"), active, transition_time(ui));
    let fill = fx::lerp_color(
        Color32::TRANSPARENT,
        fx::with_alpha(active_color, active_fill_alpha),
        t,
    );
    let stroke = if t > 0.02 {
        Stroke::new(0.8_f32, fx::with_alpha(active_color, 0.65 * t))
    } else {
        Stroke::NONE
    };
    let text = fx::lerp_color(theme.text_muted_c32(), active_color, t);
    (fill, stroke, text)
}

/// Crisp animated underline indicator sliding between active segmented tools.
pub(super) fn paint_selection_slider(
    ui: &egui::Ui,
    theme: &ThemeConfig,
    id: &str,
    target: Option<Rect>,
) {
    let Some(target) = target else {
        return;
    };
    let rect = fx::animate_rect(
        ui.ctx(),
        egui::Id::new("toolbar_slider").with(id),
        target,
        transition_time(ui) * 1.4,
    );
    let bar = Rect::from_min_max(
        Pos2::new(rect.left() + 5.0, rect.bottom() - 2.2),
        Pos2::new(rect.right() - 5.0, rect.bottom() - 0.5),
    );
    if bar.width() <= 0.0 {
        return;
    }
    ui.painter().rect_filled(bar, 1.0, theme.accent_c32());
}

/// Short label shown on the single "Seguir" button for the current
/// combination of horizontal and vertical follow modes.
pub(crate) fn follow_summary_label(
    lang: crate::config::AppLanguage,
    mode: AutoScrollMode,
    vertical: bool,
) -> String {
    let horizontal = match mode {
        AutoScrollMode::Off => lang.tr("Seguir: off", "Follow: off"),
        AutoScrollMode::StationaryCursor => lang.tr("Seguir: cursor", "Follow: cursor"),
        AutoScrollMode::PageScroll => lang.tr("Seguir: página", "Follow: page"),
    };
    if vertical {
        format!("{horizontal} + V ▾")
    } else {
        format!("{horizontal} ▾")
    }
}

/// One menu replacing the former H:Off / H:Cur / H:Pg / V:Nt buttons and
/// their hidden right-click sliders.
pub(super) fn draw_follow_menu(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    piano_roll: &mut PianoRollState,
) {
    let active =
        piano_roll.auto_scroll_mode != AutoScrollMode::Off || piano_roll.vertical_pitch_follow;
    let label = follow_summary_label(
        lang,
        piano_roll.auto_scroll_mode,
        piano_roll.vertical_pitch_follow,
    );
    let color = if active {
        theme.accent_c32()
    } else {
        theme.text_muted_c32()
    };
    ui.menu_button(RichText::new(label).size(9.5).color(color), |ui| {
        ui.set_min_width(240.0);
        ui.label(
            RichText::new(lang.tr("Horizontal", "Horizontal"))
                .strong()
                .size(10.0),
        );
        for (mode, text) in [
            (AutoScrollMode::Off, lang.tr("Desligado", "Off")),
            (
                AutoScrollMode::StationaryCursor,
                lang.tr(
                    "Cursor fixo (a tela rola)",
                    "Stationary cursor (view scrolls)",
                ),
            ),
            (
                AutoScrollMode::PageScroll,
                lang.tr("Por página", "Page by page"),
            ),
        ] {
            ui.radio_value(&mut piano_roll.auto_scroll_mode, mode, text);
        }
        if piano_roll.auto_scroll_mode == AutoScrollMode::StationaryCursor {
            ui.add(
                egui::Slider::new(&mut piano_roll.horizontal_follow_smoothing_ms, 0.0..=1000.0)
                    .suffix(" ms")
                    .text(lang.tr("Suavidade", "Smoothing")),
            );
            ui.add(
                egui::Slider::new(&mut piano_roll.follow_cursor_pct, 0.0..=100.0)
                    .suffix("%")
                    .text(lang.tr("Posição do cursor", "Cursor position")),
            );
            ui.add(
                egui::Slider::new(&mut piano_roll.follow_min_pct, 0.0..=98.0)
                    .suffix("%")
                    .text(lang.tr("Limite inicial", "Start limit")),
            );
            ui.add(
                egui::Slider::new(&mut piano_roll.follow_max_pct, 2.0..=100.0)
                    .suffix("%")
                    .text(lang.tr("Limite final", "End limit")),
            );
        }
        ui.separator();
        ui.label(
            RichText::new(lang.tr("Vertical", "Vertical"))
                .strong()
                .size(10.0),
        );
        ui.checkbox(
            &mut piano_roll.vertical_pitch_follow,
            lang.tr("Acompanhar a altura das notas", "Follow note pitch"),
        );
        if piano_roll.vertical_pitch_follow {
            ui.add(
                egui::Slider::new(&mut piano_roll.vertical_follow_smoothing_ms, 0.0..=1000.0)
                    .suffix(" ms")
                    .text(lang.tr("Suavidade", "Smoothing")),
            );
        }
    })
    .response
    .on_hover_text(lang.tr(
        "Como a visão acompanha a reprodução",
        "How the view follows playback",
    ));
}
