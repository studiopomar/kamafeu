use crate::gui::types::EditTool;
use crate::gui::KamafeuStudioApp;
use eframe::egui;
use eframe::egui::Key;

impl KamafeuStudioApp {
    pub(super) fn update_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        crate::gui::history::normalize_text_history_shortcuts(ctx);
        let text_has_focus = crate::gui::history::text_edit_has_focus(ctx);
        // An untouched inline editor (for example the next note after Tab)
        // must not swallow undo for the lyric just committed on the previous note.
        let inline_is_clean = self
            .piano_roll_state
            .editing_lyric_index
            .and_then(|i| self.current_notes().get(i))
            .is_some_and(|note| self.piano_roll_state.lyric_buffer == note.lyric)
            || self
                .piano_roll_state
                .editing_phoneme_index
                .and_then(|(note, phone)| {
                    self.piano_roll_state
                        .note_phonemes_cache
                        .get(note)
                        .and_then(|phones| phones.get(phone))
                })
                .is_some_and(|phone| self.piano_roll_state.phoneme_buffer == phone.alias);
        let inline_text = if self.piano_roll_state.editing_lyric_index.is_some() {
            &self.piano_roll_state.lyric_buffer
        } else {
            &self.piano_roll_state.phoneme_buffer
        };
        let local_redo_available =
            ctx.memory(|memory| memory.focused())
                .and_then(|id| egui::text_edit::TextEditState::load(ctx, id))
                .is_some_and(|state| {
                    let cursor = state.cursor.char_range().unwrap_or_else(|| {
                        egui::text::CCursorRange::one(egui::text::CCursor::new(0))
                    });
                    state.undoer().has_redo(&(cursor, inline_text.clone()))
                });
        let incoming_text = ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut
                )
            })
        });
        if !text_has_focus || (inline_is_clean && !incoming_text) {
            if let Some(action) = crate::gui::history::history_shortcut(ctx) {
                if !(text_has_focus
                    && local_redo_available
                    && action == crate::gui::history::HistoryAction::Redo)
                {
                    crate::gui::history::consume_history_shortcut(ctx);
                    self.apply_project_history(ctx, action);
                    return;
                }
            }
        }
        let is_editing_lyric = self.piano_roll_state.editing_lyric_index.is_some();
        // Text widgets own the keyboard whenever they have focus. Checking
        // this before dispatching any shortcut prevents ordinary typed keys,
        // Backspace, and Space from leaking into editor commands.
        if is_editing_lyric || text_has_focus {
            return;
        }

        if !is_editing_lyric {
            let mut toggle_play = false;
            ctx.input(|i| {
                let space_released = i.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key {
                            key: Key::Space,
                            pressed: false,
                            repeat: false,
                            ..
                        }
                    )
                });
                if i.key_released(Key::Space) || space_released {
                    toggle_play = true;
                }
            });
            if toggle_play {
                if self.transport_is_active() {
                    self.pause_audio();
                } else {
                    self.play_current_track();
                }
            }
        }

        let is_editing_lyric = self.piano_roll_state.editing_lyric_index.is_some();

        if !is_editing_lyric {
            let mut do_delete_annotation = false;
            let mut do_cut = false;
            let mut do_copy = false;
            let mut do_paste = false;
            let mut do_duplicate = false;
            let mut do_delete = false;
            let mut do_new = false;
            let mut do_open = false;
            let mut do_save = false;
            let mut do_save_as = false;
            let mut do_export = false;
            let transpose_semitones: i32 = 0;
            let mut nudge_ms: f64 = 0.0;
            let mut duration_nudge_ms: f64 = 0.0;

            let mut do_save_version = false;
            let mut do_toggle_log = false;
            let mut do_toggle_prefs = false;
            let mut do_select_all = false;
            let mut do_deselect_all = false;
            let mut do_toggle_drawer = false;
            let mut do_toggle_phonemes = false;
            let mut do_toggle_envelope = false;
            let mut do_toggle_inspector = false;
            let mut do_toggle_arrangement = false;
            let mut do_toggle_maximize = false;
            let mut do_toggle_mute = false;
            let mut do_reset_zoom = false;
            let mut do_open_help = false;
            let mut do_toggle_command_palette = false;

            ctx.input(|i| {
                let has_cmd_or_ctrl = i.modifiers.command || i.modifiers.ctrl;

                if has_cmd_or_ctrl && i.key_pressed(Key::N) {
                    do_new = true;
                } else if i.key_pressed(Key::N) || i.key_pressed(Key::Num2) {
                    self.piano_roll_state.active_tool = EditTool::Pencil;
                }
                if i.key_pressed(Key::V) || i.key_pressed(Key::Num1) {
                    self.piano_roll_state.active_tool = EditTool::Pointer;
                }
                if i.key_pressed(Key::B) && !has_cmd_or_ctrl || i.key_pressed(Key::Num3) {
                    self.piano_roll_state.active_tool = EditTool::Brush;
                }
                if i.key_pressed(Key::P) || i.key_pressed(Key::Num4) {
                    self.piano_roll_state.active_tool = EditTool::PitchDraw;
                }
                if i.key_pressed(Key::C) && !has_cmd_or_ctrl || i.key_pressed(Key::Num5) {
                    self.piano_roll_state.active_tool = EditTool::Slice;
                }
                if i.key_pressed(Key::E) && !has_cmd_or_ctrl || i.key_pressed(Key::Num6) {
                    self.piano_roll_state.active_tool = EditTool::Eraser;
                }
                if (i.key_pressed(Key::D) && !has_cmd_or_ctrl && !i.modifiers.alt)
                    || i.key_pressed(Key::Num7)
                {
                    self.piano_roll_state.active_tool = EditTool::Annotation;
                }
                if i.key_pressed(Key::Num8) {
                    self.piano_roll_state.active_tool = EditTool::Chord;
                }
                if i.key_pressed(Key::Num9) {
                    self.piano_roll_state.active_tool = EditTool::Audition;
                }

                // Atalhos de Loop In / Out com I/O ou [/]
                if (!has_cmd_or_ctrl && i.key_pressed(Key::I)) || i.key_pressed(Key::OpenBracket) {
                    let playhead = self.piano_roll_state.playhead_ms;
                    self.piano_roll_state.loop_start_ms = playhead
                        .min(self.piano_roll_state.loop_end_ms - 20.0)
                        .max(0.0);
                    self.piano_roll_state.loop_enabled = true;
                    self.transport_state.loop_enabled = true;
                }
                if (!has_cmd_or_ctrl && i.key_pressed(Key::O)) || i.key_pressed(Key::CloseBracket) {
                    let playhead = self.piano_roll_state.playhead_ms;
                    self.piano_roll_state.loop_end_ms =
                        playhead.max(self.piano_roll_state.loop_start_ms + 20.0);
                    self.piano_roll_state.loop_enabled = true;
                    self.transport_state.loop_enabled = true;
                }

                // Home para rebobinar até 0 ms
                if i.key_pressed(Key::Home) {
                    self.piano_roll_state.playhead_ms = 0.0;
                    self.pause_audio();
                }

                // Ctrl+L: Define o Loop exatamente para cobrir as notas selecionadas
                if has_cmd_or_ctrl
                    && !i.modifiers.shift
                    && !i.modifiers.alt
                    && i.key_pressed(Key::L)
                {
                    if let Some(part) = self.project.parts.get(self.active_track_index) {
                        let selected_notes: Vec<&crate::project::model::UNote> = self
                            .piano_roll_state
                            .selected_note_indices
                            .iter()
                            .filter_map(|&idx| part.notes.get(idx))
                            .collect();
                        if !selected_notes.is_empty() {
                            let min_pos = selected_notes
                                .iter()
                                .map(|n| n.position_ms)
                                .fold(f64::INFINITY, f64::min);
                            let max_end = selected_notes
                                .iter()
                                .map(|n| n.position_ms + n.duration_ms)
                                .fold(f64::NEG_INFINITY, f64::max);
                            if max_end > min_pos {
                                self.piano_roll_state.loop_start_ms = min_pos;
                                self.piano_roll_state.loop_end_ms = max_end;
                                self.piano_roll_state.loop_enabled = true;
                                self.transport_state.loop_enabled = true;
                            }
                        }
                    }
                }

                // Ctrl+G: Alterna ciclicamente o Grid Snap (Auto -> 1/16 -> 1/8 -> 1/4 -> Freeform)
                if has_cmd_or_ctrl && i.key_pressed(Key::G) {
                    self.transport_state.grid_snap = match self.transport_state.grid_snap {
                        crate::gui::types::GridSnapOption::Auto => {
                            crate::gui::types::GridSnapOption::Snap1_16
                        }
                        crate::gui::types::GridSnapOption::Snap1_16 => {
                            crate::gui::types::GridSnapOption::Snap1_8
                        }
                        crate::gui::types::GridSnapOption::Snap1_8 => {
                            crate::gui::types::GridSnapOption::Snap1_4
                        }
                        crate::gui::types::GridSnapOption::Snap1_4 => {
                            crate::gui::types::GridSnapOption::Freeform
                        }
                        _ => crate::gui::types::GridSnapOption::Auto,
                    };
                }

                // Alt+D: Limpa a última anotação ou desenho
                if i.modifiers.alt && i.key_pressed(Key::D) {
                    do_delete_annotation = true;
                }

                if i.key_pressed(Key::L)
                    && !has_cmd_or_ctrl
                    && !i.modifiers.alt
                    && !i.modifiers.shift
                {
                    self.transport_state.loop_enabled = !self.transport_state.loop_enabled;
                    self.piano_roll_state.loop_enabled = self.transport_state.loop_enabled;
                }
                if i.key_pressed(Key::S)
                    && !has_cmd_or_ctrl
                    && !i.modifiers.alt
                    && !i.modifiers.shift
                {
                    self.transport_state.preview_selection_only =
                        !self.transport_state.preview_selection_only;
                }
                if has_cmd_or_ctrl && i.modifiers.shift && i.key_pressed(Key::L) {
                    self.lyrics_dialog_state.is_open = true;
                }
                if has_cmd_or_ctrl && i.modifiers.alt && i.key_pressed(Key::L) {
                    self.lyrics_dialog_state.is_open = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::H) {
                    self.humanize_dialog_state.is_open = !self.humanize_dialog_state.is_open;
                }
                if has_cmd_or_ctrl && i.modifiers.alt && i.key_pressed(Key::F) {
                    if !self.fx_rack_dialog_state.is_open {
                        self.fx_rack_dialog_state.target_track = Some(self.active_track_index);
                        self.fx_rack_dialog_state.is_open = true;
                    } else {
                        self.fx_rack_dialog_state.is_open = false;
                    }
                }
                if has_cmd_or_ctrl && i.modifiers.alt && i.key_pressed(Key::P) {
                    self.autopitch_window_open = true;
                }
                if has_cmd_or_ctrl && i.modifiers.alt && i.key_pressed(Key::T) {
                    self.theme_customizer_open = !self.theme_customizer_open;
                }

                if has_cmd_or_ctrl && i.key_pressed(Key::O) {
                    do_open = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::S) {
                    if i.modifiers.alt {
                        do_save_version = true;
                    } else if i.modifiers.shift {
                        do_save_as = true;
                    } else {
                        do_save = true;
                    }
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::E) {
                    do_export = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::L) {
                    do_toggle_log = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::Comma) {
                    do_toggle_prefs = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::K) {
                    do_toggle_command_palette = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::A) {
                    if i.modifiers.shift {
                        do_deselect_all = true;
                    } else {
                        do_select_all = true;
                    }
                }
                if i.key_pressed(Key::F1) || (has_cmd_or_ctrl && i.key_pressed(Key::Slash)) {
                    do_open_help = true;
                }
                if i.key_pressed(Key::Tab) {
                    do_toggle_drawer = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::B) {
                    do_toggle_inspector = true;
                }
                if i.modifiers.alt && i.key_pressed(Key::A) {
                    do_toggle_arrangement = true;
                }
                if i.modifiers.alt && i.key_pressed(Key::O) {
                    do_toggle_phonemes = true;
                }
                if i.key_pressed(Key::O)
                    && !has_cmd_or_ctrl
                    && !i.modifiers.alt
                    && !i.modifiers.shift
                {
                    do_toggle_envelope = true;
                }
                if i.key_pressed(Key::F11) {
                    let is_fs = i.viewport().fullscreen.unwrap_or(false);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!is_fs));
                }
                if (i.modifiers.shift && i.key_pressed(Key::F))
                    || (i.modifiers.alt && i.key_pressed(Key::M))
                {
                    do_toggle_maximize = true;
                }
                if i.key_pressed(Key::M) && !has_cmd_or_ctrl {
                    do_toggle_mute = true;
                }

                if has_cmd_or_ctrl && i.key_pressed(Key::X) {
                    do_cut = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::C) {
                    do_copy = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::V) {
                    do_paste = true;
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::D) {
                    do_duplicate = true;
                }
                if i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace) {
                    do_delete = true;
                }

                if i.modifiers.shift {
                    if i.key_pressed(Key::ArrowLeft) {
                        duration_nudge_ms -= 50.0;
                    }
                    if i.key_pressed(Key::ArrowRight) {
                        duration_nudge_ms += 50.0;
                    }
                } else {
                    if i.key_pressed(Key::ArrowLeft) {
                        nudge_ms -= 50.0;
                    }
                    if i.key_pressed(Key::ArrowRight) {
                        nudge_ms += 50.0;
                    }
                }

                if has_cmd_or_ctrl && (i.key_pressed(Key::Equals) || i.key_pressed(Key::Plus)) {
                    self.piano_roll_state.px_per_ms =
                        (self.piano_roll_state.px_per_ms * 1.25).min(1.0);
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::Minus) {
                    self.piano_roll_state.px_per_ms =
                        (self.piano_roll_state.px_per_ms * 0.8).max(0.05);
                }
                if has_cmd_or_ctrl && i.key_pressed(Key::Num0) {
                    do_reset_zoom = true;
                }
            });

            if do_new {
                self.new_project();
            }
            if do_open {
                self.open_project_dialog();
            }
            if do_save {
                self.save_project();
            }
            if do_save_version {
                self.save_project_incremental_version();
            }
            if do_save_as {
                self.save_project_as_dialog();
            }
            if do_export {
                self.export_wav();
            }
            if do_toggle_log {
                self.render_log_window_open = !self.render_log_window_open;
            }
            if do_toggle_prefs {
                self.preferences_window_open = !self.preferences_window_open;
            }
            if do_open_help {
                self.shortcuts_guide_open = true;
            }
            if do_toggle_command_palette {
                self.command_palette_open = !self.command_palette_open;
                if self.command_palette_open {
                    self.command_palette_query.clear();
                    self.command_palette_selected = 0;
                }
            }
            if do_toggle_drawer {
                self.piano_roll_state.show_parameters_drawer =
                    !self.piano_roll_state.show_parameters_drawer;
            }
            if do_toggle_phonemes {
                self.piano_roll_state.show_phoneme_ruler =
                    !self.piano_roll_state.show_phoneme_ruler;
            }
            if do_toggle_envelope {
                self.piano_roll_state.show_envelope_handles =
                    !self.piano_roll_state.show_envelope_handles;
            }
            if do_toggle_inspector {
                self.piano_roll_state.show_inspector = !self.piano_roll_state.show_inspector;
                if self.piano_roll_state.show_inspector && self.piano_roll_state.is_maximized {
                    self.piano_roll_state.is_maximized = false;
                }
            }
            if do_toggle_arrangement {
                self.piano_roll_state.show_arrangement_view =
                    !self.piano_roll_state.show_arrangement_view;
                if self.piano_roll_state.show_arrangement_view && self.piano_roll_state.is_maximized
                {
                    self.piano_roll_state.is_maximized = false;
                }
            }
            if do_toggle_maximize {
                self.piano_roll_state.is_maximized = !self.piano_roll_state.is_maximized;
                if !self.piano_roll_state.is_maximized
                    && !self.piano_roll_state.show_arrangement_view
                    && !self.piano_roll_state.show_inspector
                    && !self.piano_roll_state.show_phoneme_ruler
                {
                    self.piano_roll_state.show_arrangement_view = true;
                    self.piano_roll_state.show_inspector = true;
                    self.piano_roll_state.show_phoneme_ruler = true;
                }
            }
            if do_toggle_mute {
                if let Some(track) = self.project.tracks.get_mut(self.active_track_index) {
                    track.mute = !track.mute;
                }
            }
            if do_reset_zoom {
                self.piano_roll_state.px_per_ms = 0.25;
                self.piano_roll_state.row_height = 22.0;
            }
            if do_select_all {
                let note_count = self.current_notes().len();
                self.piano_roll_state.selected_note_indices = (0..note_count).collect();
                self.piano_roll_state.selected_note_index =
                    if note_count > 0 { Some(0) } else { None };
            }
            if do_deselect_all {
                self.piano_roll_state.selected_note_indices.clear();
                self.piano_roll_state.selected_note_index = None;
            }

            if do_delete_annotation && !self.project.annotations.is_empty() {
                self.push_history();
                self.project.annotations.pop();
            }
            if do_cut {
                self.cut_selected_notes();
            }
            if do_copy {
                self.copy_selected_notes();
            }
            if do_paste {
                self.paste_notes();
            }
            if do_duplicate {
                if let Some(sel_idx) = self.piano_roll_state.selected_note_index {
                    let notes = self.current_notes();
                    if sel_idx < notes.len() {
                        let mut dup = notes[sel_idx].clone();
                        dup.position_ms += dup.duration_ms;
                        self.push_history();
                        self.current_notes_mut().push(dup);
                        self.piano_roll_state.selected_note_index =
                            Some(self.current_notes().len() - 1);
                    }
                }
            }
            if do_delete {
                self.delete_selected_notes();
            }
            if transpose_semitones != 0 {
                self.transpose_selected_note(transpose_semitones);
            }
            if nudge_ms != 0.0 {
                if let Some(sel_idx) = self.piano_roll_state.selected_note_index {
                    self.push_history();
                    let notes = self.current_notes_mut();
                    if sel_idx < notes.len() {
                        notes[sel_idx].position_ms =
                            (notes[sel_idx].position_ms + nudge_ms).max(0.0);
                    }
                }
            }
            if duration_nudge_ms != 0.0 {
                if let Some(sel_idx) = self.piano_roll_state.selected_note_index {
                    self.push_history();
                    let notes = self.current_notes_mut();
                    if sel_idx < notes.len() {
                        notes[sel_idx].duration_ms =
                            (notes[sel_idx].duration_ms + duration_nudge_ms).max(50.0);
                    }
                }
            }
        }
    }
}
