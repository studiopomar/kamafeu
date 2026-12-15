use crate::gui::arrangement::draw_arrangement_view;
use crate::gui::KamafeuStudioApp;
use eframe::egui;

impl KamafeuStudioApp {
    pub(crate) fn draw_arrangement_inner(&mut self, ui: &mut egui::Ui) {
        // Undo preparation used to clone the entire project whenever any
        // primary button was held anywhere in the app. Restrict it to a press
        // that actually began over the arrangement panel.
        let pointer_is_over_arrangement = ui.input(|input| {
            input
                .pointer
                .press_origin()
                .or(input.pointer.interact_pos())
                .is_some_and(|pos| ui.max_rect().contains(pos))
        });
        let mut arrangement_snapshot_before = if self.pending_edit_snapshot.is_none()
            && ui.input(|i| {
                (pointer_is_over_arrangement
                    && (i.pointer.primary_down()
                        || i.pointer.secondary_down()
                        || i.pointer.any_released()))
                    || (i.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Key { pressed: true, .. } | egui::Event::Text(_)
                        )
                    }))
            }) {
            Some(self.project.clone())
        } else {
            None
        };

        let actual_h = ui.max_rect().height().clamp(60.0, 500.0);
        self.piano_roll_state.arrangement_height = actual_h;

        let mut master_fx = self.project.master_fx.clone().unwrap_or_default();
        let original_master_fx = master_fx.clone();

        let mut available_singers = self.singers_list.clone();
        for p in &self.config.recent_voicebanks {
            if !available_singers.iter().any(|s| &s.path == p) {
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Voicebank")
                    .to_string();
                available_singers.push(crate::oto::SingerInfo {
                    name,
                    author: String::new(),
                    web: None,
                    path: p.clone(),
                    image_path: None,
                    voice_type: "UTAU".to_string(),
                    selectable: true,
                    is_native_kfv2: false,
                    diagnostic: None,
                });
            }
        }
        for t in &self.project.tracks {
            if !t.singer.is_empty() && !available_singers.iter().any(|s| s.name == t.singer) {
                let path = t
                    .voicebank_path
                    .as_ref()
                    .map(std::path::PathBuf::from)
                    .unwrap_or_else(|| std::path::PathBuf::from(&t.singer));
                available_singers.push(crate::oto::SingerInfo {
                    name: t.singer.clone(),
                    author: String::new(),
                    web: None,
                    path,
                    image_path: None,
                    voice_type: String::new(),
                    selectable: true,
                    is_native_kfv2: false,
                    diagnostic: None,
                });
            }
        }

        let mut singer_to_activate = None;
        let mut arrangement_ctx = crate::gui::arrangement::ArrangementContext {
            theme: &self.config.theme,
            tracks: &mut self.project.tracks,
            parts: &mut self.project.parts,
            wave_parts: &mut self.project.wave_parts,
            active_track_index: &mut self.active_track_index,
            active_part_index: &mut self.piano_roll_state.active_part_index,
            playhead_ms: &mut self.piano_roll_state.playhead_ms,
            px_per_ms: &mut self.piano_roll_state.arrangement_zoom,
            bpm: self.transport_state.bpm,
            horizontal_scroll_offset: &mut self
                .piano_roll_state
                .arrangement_horizontal_scroll_offset,
            vertical_scroll_offset: &mut self.piano_roll_state.arrangement_vertical_scroll_offset,
            horizontal_follow_user_override: &mut self.piano_roll_state.arrangement_follow_override,
            drag_track: &mut self.piano_roll_state.arrangement_drag_track,
            track_meters: &mut self.piano_roll_state.arrangement_track_meters,
            is_playing: self.piano_roll_state.is_playing,
            fx_rack_dialog_state: &mut self.fx_rack_dialog_state,
            lang: self.config.language,
            master_fx: &mut master_fx,
            available_singers: &available_singers,
            singer_to_activate: &mut singer_to_activate,
        };
        let arrangement_changed = draw_arrangement_view(ui, &mut arrangement_ctx);
        if master_fx != original_master_fx {
            self.project.master_fx = Some(master_fx);
        }

        if let Some((track_idx, singer_name, opt_path)) = singer_to_activate {
            self.active_track_index = track_idx;
            let path = opt_path.or_else(|| self.find_singer_path_by_name(&singer_name));
            if let Some(p) = path {
                self.activate_singer_path(&p);
            } else if let Some(track) = self.project.tracks.get_mut(track_idx) {
                track.singer = singer_name;
            }
            self.sync_active_track_voicebank();
        }

        if arrangement_changed {
            let pointer_down = ui.input(|i| i.pointer.primary_down() || i.pointer.secondary_down());
            if pointer_down || crate::gui::history::text_edit_has_focus(ui.ctx()) {
                if self.pending_edit_snapshot.is_none() {
                    if let Some(snapshot) = arrangement_snapshot_before.as_ref() {
                        self.pending_edit_snapshot = Some(snapshot.clone());
                    }
                }
            } else {
                if let Some(snapshot) = self.pending_edit_snapshot.take() {
                    self.undo_manager.push_state(snapshot);
                    self.project.bump_revision();
                } else if let Some(snapshot) = arrangement_snapshot_before.take() {
                    // A click commits on release. Move the captured snapshot
                    // into history instead of cloning the whole project again.
                    self.undo_manager.push_state(snapshot);
                    self.project.bump_revision();
                }
            }
            self.is_dirty = true;
        }
    }
}
