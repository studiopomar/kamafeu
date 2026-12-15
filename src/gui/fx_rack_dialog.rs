use crate::audio::FxRackConfig;
use crate::config::AppLanguage;
use crate::gui::theme::ThemeConfig;
use crate::project::model::UTrack;
use eframe::egui::{self, Frame};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FxRackDialogState {
    pub is_open: bool,
    pub target_track: Option<usize>, // None = Master FX, Some(idx) = Track FX
    pub selected_module: u8,
    pub(crate) pointer_down: bool,
    pub(crate) text_input_active: bool,
    pub(crate) history_action: Option<crate::gui::history::HistoryAction>,
}

impl Default for FxRackDialogState {
    fn default() -> Self {
        Self {
            is_open: false,
            target_track: None,
            selected_module: 0,
            pointer_down: false,
            text_input_active: false,
            history_action: None,
        }
    }
}

pub fn draw_fx_rack_dialog(
    ctx: &egui::Context,
    lang: AppLanguage,
    theme: &ThemeConfig,
    state: &mut FxRackDialogState,
    master_fx_config: &mut FxRackConfig,
    tracks: &mut [UTrack],
    project_changed: &mut bool,
) {
    if !state.is_open {
        return;
    }

    // Determine target track and config to edit
    let num_tracks = tracks.len();
    if let Some(t_idx) = state.target_track {
        if t_idx >= num_tracks {
            state.target_track = if num_tracks > 0 { Some(0) } else { None };
        }
    }

    let dialog_title = match state.target_track {
        Some(idx) => {
            let name = tracks
                .get(idx)
                .map(|t| t.name.as_str())
                .unwrap_or(lang.tr("Faixa", "Track"));
            format!(
                "{} - {} {}: {}",
                lang.tr("Rack de Efeitos DSP", "DSP Effects Rack"),
                lang.tr("Faixa", "Track"),
                idx + 1,
                name
            )
        }
        None => format!(
            "{} - Master",
            lang.tr("Rack de Efeitos DSP", "DSP Effects Rack")
        ),
    };

    let mut trigger_close = false;

    let mut working_fx = match state.target_track {
        Some(idx) => tracks
            .get(idx)
            .and_then(|t| t.fx_rack.clone())
            .unwrap_or_default(),
        None => master_fx_config.clone(),
    };
    let initial_fx = working_fx.clone();
    let initial_target = state.target_track;

    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("fx_rack_native_viewport"),
        egui::ViewportBuilder::default()
            .with_title(format!("{} - Kamafeu", dialog_title))
            .with_inner_size([760.0, 620.0])
            .with_min_inner_size([540.0, 480.0]),
        |ctx, _class| {
            crate::gui::history::normalize_text_history_shortcuts(ctx);
            state.pointer_down =
                ctx.input(|i| i.pointer.primary_down() || i.pointer.secondary_down());
            if !crate::gui::history::text_edit_has_focus(ctx) {
                state.history_action = crate::gui::history::history_shortcut(ctx);
                if state.history_action.is_some() {
                    crate::gui::history::consume_history_shortcut(ctx);
                }
            }
            egui::CentralPanel::default()
                .frame(
                    Frame::none()
                        .fill(theme.bg_panel_c32())
                        .inner_margin(egui::Margin::same(12.0)),
                )
                .show(ctx, |ui| {
                    crate::gui::fx_rack_ui::render_fx_rack_ui(
                        ui,
                        lang,
                        theme,
                        &dialog_title,
                        state,
                        tracks,
                        &mut working_fx,
                        &mut trigger_close,
                    );
                });

            state.text_input_active = crate::gui::history::text_edit_has_focus(ctx);
            if ctx.input(|i| i.viewport().close_requested()) {
                trigger_close = true;
            }
        },
    );

    if state.target_track == initial_target && working_fx != initial_fx {
        match state.target_track {
            Some(idx) => {
                if let Some(track) = tracks.get_mut(idx) {
                    track.fx_rack = Some(working_fx);
                }
            }
            None => {
                *master_fx_config = working_fx;
            }
        }
        *project_changed = true;
    }

    if trigger_close {
        state.is_open = false;
    }
}
