use crate::gui::KamafeuStudioApp;
use eframe::egui;

impl KamafeuStudioApp {
    pub(super) fn show_fx_rack_dialog(&mut self, ctx: &egui::Context) {
        if self.fx_rack_dialog_state.is_open {
            let lang = self.config.language;
            let theme = self.config.theme.clone();
            let mut state = self.fx_rack_dialog_state;
            let was_dragging = state.pointer_down || state.text_input_active;
            state.history_action = None;
            let tracks_before = self.project.tracks.clone();
            let master_before = self.project.master_fx.clone();
            let mut fx_config = self.project.master_fx.clone().unwrap_or_default();
            let mut changed = false;
            crate::gui::fx_rack_dialog::draw_fx_rack_dialog(
                ctx,
                lang,
                &theme,
                &mut state,
                &mut fx_config,
                &mut self.project.tracks,
                &mut changed,
            );
            if !state.is_open {
                state.pointer_down = false;
                state.text_input_active = false;
            }
            self.fx_rack_dialog_state = state;
            if changed && state.target_track.is_none() {
                self.project.master_fx = Some(fx_config);
            }
            if changed {
                // Track FX are edited inside the native viewport. Rebuild the
                // before state from the tracks captured before drawing it.
                let mut snapshot = self.project.clone();
                snapshot.tracks = tracks_before;
                snapshot.master_fx = master_before;
                if snapshot != self.project {
                    if state.pointer_down || state.text_input_active {
                        self.pending_edit_snapshot.get_or_insert(snapshot);
                    } else {
                        let before = self.pending_edit_snapshot.take().unwrap_or(snapshot);
                        self.undo_manager.push_state(before);
                    }
                }
            } else if was_dragging && !state.pointer_down && !state.text_input_active {
                if let Some(before) = self.pending_edit_snapshot.take() {
                    if before != self.project {
                        self.undo_manager.push_state(before);
                    }
                }
            }
            if changed {
                self.is_dirty = true;
                self.fx_preview_refresh_pending = state.target_track.is_some();
            }
            if self.fx_preview_refresh_pending && !ctx.input(|input| input.pointer.primary_down()) {
                self.fx_preview_refresh_pending = false;
                if self.transport_is_active() {
                    self.pause_audio();
                    self.play_current_track();
                    self.transport_state.status_message = lang
                        .tr(
                            "FX alterado; prévia atualizada na posição atual",
                            "FX changed; preview refreshed at the current position",
                        )
                        .to_string();
                }
            }
            if let Some(action) = state.history_action {
                self.apply_project_history(ctx, action);
            }
        }
    }
}
