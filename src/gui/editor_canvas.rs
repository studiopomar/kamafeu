use crate::gui::piano_roll::draw_piano_roll;
use crate::gui::KamafeuStudioApp;
use eframe::egui;
use eframe::egui::CentralPanel;
use eframe::egui::Frame;

impl KamafeuStudioApp {
    pub(super) fn update_editor_canvas(&mut self, ctx: &egui::Context) {
        let text_input_owns_keyboard = crate::gui::history::text_edit_has_focus(ctx);
        let inline_editing = self.piano_roll_state.editing_lyric_index.is_some()
            || self.piano_roll_state.editing_phoneme_index.is_some();
        // Capture o projeto antes do evento que pode iniciar uma edição. O
        // callback do piano roll é processado depois do desenho do frame, quando
        // a nota já pode ter sido alterada; clonar ali produzia estados parciais.
        let piano_edit_snapshot = ctx
            .input(|input| {
                let pointer_started =
                    input.pointer.primary_pressed() || input.pointer.secondary_pressed();
                let edit_key_started = !text_input_owns_keyboard
                    && [
                        egui::Key::Enter,
                        egui::Key::Tab,
                        egui::Key::Delete,
                        egui::Key::Backspace,
                        egui::Key::ArrowUp,
                        egui::Key::ArrowDown,
                    ]
                    .into_iter()
                    .any(|key| input.key_pressed(key));
                let inline_commit = inline_editing
                    && (input.key_pressed(egui::Key::Enter)
                        || input.key_pressed(egui::Key::Tab)
                        || input.pointer.any_released());
                pointer_started || edit_key_started || inline_commit
            })
            .then(|| self.project.clone());

        let is_modular =
            self.config.layout.modular_workspace && !self.piano_roll_state.is_maximized;
        let window_title = self.config.language.tr("Piano Roll", "Piano Roll");
        let bg_canvas = self.config.theme.bg_canvas_c32();
        let is_mobile = super::touch_first_layout(ctx);

        if is_mobile {
            match self.active_mobile_tab {
                crate::gui::types::MobileViewTab::PianoRoll => {
                    CentralPanel::default()
                        .frame(Frame::none().fill(bg_canvas))
                        .show(ctx, |ui| {
                            self.draw_piano_roll_panel(ui, piano_edit_snapshot);
                        });
                }
                crate::gui::types::MobileViewTab::Arrangement => {
                    CentralPanel::default()
                        .frame(Frame::none().fill(self.config.theme.bg_panel_c32()))
                        .show(ctx, |ui| {
                            egui::ScrollArea::both()
                                .auto_shrink([false, false])
                                .drag_to_scroll(true)
                                .show(ui, |ui| {
                                    self.draw_arrangement_inner(ui);
                                });
                        });
                }
                crate::gui::types::MobileViewTab::Inspector => {
                    CentralPanel::default()
                        .frame(Frame::none().fill(self.config.theme.bg_panel_c32()))
                        .show(ctx, |ui| {
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .drag_to_scroll(true)
                                .show(ui, |ui| {
                                    self.draw_inspector_inner(ui);
                                });
                        });
                }
                crate::gui::types::MobileViewTab::Settings => {
                    CentralPanel::default()
                        .frame(Frame::none().fill(self.config.theme.bg_panel_c32()))
                        .show(ctx, |ui| {
                            self.draw_mobile_settings(ui);
                        });
                }
            }
            return;
        }

        let pending_snap = match self.workspace_snap_rect.take() {
            Some((crate::gui::workspace::WorkspacePane::PianoRoll, rect)) if is_modular => {
                Some(rect)
            }
            other => {
                self.workspace_snap_rect = other;
                None
            }
        };
        let mut snap_after_drag = None;

        if is_modular {
            let mut window = egui::Window::new(window_title)
                .id(egui::Id::new("workspace_piano_roll"))
                .default_pos((40.0, 370.0))
                .default_size((820.0, 560.0))
                .min_size((420.0, 260.0))
                .frame(
                    Frame::none()
                        .fill(bg_canvas)
                        .rounding(self.config.theme.ui_rounding())
                        .stroke(self.config.theme.card_stroke()),
                );
            if let Some(rect) = pending_snap {
                window = window.fixed_rect(rect);
            }
            if let Some(response) = window.show(ctx, |ui| {
                self.draw_piano_roll_panel(ui, piano_edit_snapshot);
            }) {
                if response.response.drag_stopped() {
                    snap_after_drag = crate::gui::workspace::snap_target(
                        response.response.rect,
                        ctx.available_rect(),
                        20.0,
                    );
                }
            }
        } else {
            CentralPanel::default()
                .frame(Frame::none().fill(bg_canvas))
                .show(ctx, |ui| {
                    self.draw_piano_roll_panel(ui, piano_edit_snapshot);
                });
        }

        if snap_after_drag.is_some() {
            self.workspace_snap_rect =
                snap_after_drag.map(|rect| (crate::gui::workspace::WorkspacePane::PianoRoll, rect));
        }

        // Commit qualquer snapshot pendente de arraste assim que o usuário solta o botão do mouse
        let pointer_released = ctx.input(|i| i.pointer.any_released());
        if pointer_released {
            if let Some(snapshot) = self.pending_edit_snapshot.take() {
                if !crate::gui::history::projects_equivalent(&snapshot, &self.project) {
                    self.undo_manager.push_state(snapshot);
                    self.project.bump_revision();
                }
            }
        }
    }

    fn draw_piano_roll_panel(
        &mut self,
        ui: &mut egui::Ui,
        piano_edit_snapshot: Option<crate::project::model::UProject>,
    ) {
        let mut preview_freq: Option<f64> = None;
        let mut before_changed = false;
        let mut note_changed = false;
        let mut scrubbed_t: Option<f64> = None;

        let active_track = self.active_track_index;
        if self.project.parts.is_empty() {
            self.project
                .parts
                .push(crate::project::model::UVoicePart::new("Part 1", 0));
        }
        let part_idx = self
            .piano_roll_state
            .active_part_index
            .filter(|index| {
                self.project
                    .parts
                    .get(*index)
                    .is_some_and(|part| part.track_index == active_track)
            })
            .or_else(|| {
                self.project
                    .parts
                    .iter()
                    .position(|p| p.track_index == active_track)
            })
            .unwrap_or(0);
        self.piano_roll_state.active_part_index = Some(part_idx);

        let markers = self.project.markers.clone();
        let sections = self.project.sections.clone();
        let total_duration_ms = self
            .project
            .parts
            .iter()
            .map(|part| {
                part.position_ms
                    + part
                        .notes
                        .iter()
                        .map(|note| note.position_ms + note.duration_ms)
                        .fold(0.0_f64, f64::max)
            })
            .chain(
                self.project
                    .wave_parts
                    .iter()
                    .map(|wave| wave.position_ms + wave.duration_ms.max(30_000.0)),
            )
            .fold(0.0_f64, f64::max);
        let playback_status = crate::gui::piano_roll::TimelinePlaybackStatus {
            is_rendering: self.render_rx.is_some()
                || self.direct_playback_rx.is_some()
                || self.export_in_progress,
            is_playing: self.piano_roll_state.is_playing,
            render_progress: self.render_progress,
            render_event: self.render_progress_event,
            elapsed_seconds: self
                .render_progress_started_at
                .map(|started| started.elapsed().as_secs_f64())
                .unwrap_or(0.0),
            is_exporting: self.render_task_kind == Some(super::RenderTaskKind::Export),
            language: self.config.language,
            title: &self.render_status_title,
            message: &self.transport_state.status_message,
            engine: &self.selected_resampler,
            total_duration_ms,
            has_error: self.transport_state.status_message.starts_with("Erro")
                || self.transport_state.status_message.starts_with("Error"),
        };
        let active_part_position_ms = self.project.parts[part_idx].position_ms;
        let mut active_notes = self.project.parts[part_idx].notes.clone();
        let mut active_timbre_curve = self.project.parts[part_idx].timbre_curve.clone();
        let secondary_parts: Vec<_> = self
            .project
            .parts
            .iter()
            .enumerate()
            .filter(|(idx, part)| *idx != part_idx && part.track_index != active_track)
            .map(|(_, part)| part)
            .collect();

        // Sync loop state to piano_roll_state
        self.piano_roll_state.loop_enabled = self.transport_state.loop_enabled;
        self.piano_roll_state.loop_start_ms = self.transport_state.loop_start_ms;
        self.piano_roll_state.loop_end_ms = self.transport_state.loop_end_ms;

        let diffsinger_bank = self
            .project
            .tracks
            .get(active_track)
            .and_then(|track| track.voicebank_path.as_deref())
            .and_then(|path| crate::voicebank::diffsinger::DiffSingerBank::inspect(path).ok())
            .filter(|bank| bank.loadable);
        let diffsinger_language = self
            .project
            .tracks
            .get(active_track)
            .and_then(|track| track.diffsinger_language.as_deref())
            .map(str::to_owned)
            .or_else(|| {
                diffsinger_bank.as_ref().and_then(|bank| {
                    bank.language_ids
                        .contains_key("pt")
                        .then(|| "pt".to_owned())
                        .or_else(|| {
                            bank.language_ids
                                .contains_key("en")
                                .then(|| "en".to_owned())
                        })
                        .or_else(|| bank.languages.first().cloned())
                })
            });
        let diffsinger_phonemizer = self
            .project
            .tracks
            .get(active_track)
            .and_then(|track| track.diffsinger_phonemizer)
            .unwrap_or_else(|| {
                if diffsinger_language.as_deref() == Some("pt") {
                    crate::voicebank::diffsinger::DiffSingerPhonemizer::BrapaPhonetic
                } else {
                    crate::voicebank::diffsinger::DiffSingerPhonemizer::Automatic
                }
            });
        let diffsinger_speaker = self
            .project
            .tracks
            .get(active_track)
            .and_then(|track| track.diffsinger_speaker.as_deref())
            .or_else(|| {
                diffsinger_bank
                    .as_ref()
                    .and_then(|bank| bank.speakers.first().map(String::as_str))
            });
        let diffsinger_context = diffsinger_bank
            .as_ref()
            .zip(diffsinger_language.as_deref())
            .zip(diffsinger_speaker)
            .map(|((bank, language), speaker)| (bank, language, diffsinger_phonemizer, speaker));

        let envelope_menu_action = crate::gui::toolbar::draw_piano_roll_header(
            ui,
            &self.config.theme,
            self.config.language,
            &mut self.piano_roll_state,
            &mut self.transport_state.grid_snap,
            self.transport_state.bpm,
        );

        let batch_grid_step = self
            .transport_state
            .grid_snap
            .step_ms_with_zoom(self.transport_state.bpm, self.piano_roll_state.px_per_ms)
            .unwrap_or(60_000.0 / self.transport_state.bpm / 4.0);
        crate::gui::piano_roll::batch_tools::draw_toolbar(
            ui,
            &active_notes,
            &mut self.piano_roll_state,
            &self.config.theme,
            self.config.language,
            batch_grid_step,
        );

        draw_piano_roll(
            ui,
            &mut active_notes,
            Some(&mut active_timbre_curve),
            &secondary_parts,
            active_part_position_ms,
            &markers,
            &sections,
            &mut self.project.annotations,
            &mut self.piano_roll_state,
            &self.config.theme,
            self.voicebank.as_ref(),
            &mut self.phoneme_palette_state,
            self.transport_state.grid_snap,
            self.transport_state.bpm,
            self.project.time_signature_numerator,
            self.project.time_signature_denominator,
            self.vocal_mode_params.phonemizer_mode,
            diffsinger_context,
            self.config.language,
            playback_status,
            &self.selected_resampler,
            &mut |freq| preview_freq = Some(freq),
            &mut || before_changed = true,
            &mut || note_changed = true,
            &mut |t| scrubbed_t = Some(t),
        );

        // Write back only when CoW actually forked `active_notes` or
        // `active_timbre_curve`, keeping `self.project.parts` shared on idle frames.
        let notes_mutated = !active_notes.ptr_eq(&self.project.parts[part_idx].notes);
        let timbre_mutated =
            !active_timbre_curve.ptr_eq(&self.project.parts[part_idx].timbre_curve);
        if notes_mutated || timbre_mutated {
            let active_part = &mut self.project.parts[part_idx];
            if notes_mutated {
                active_part.notes = active_notes;
            }
            if timbre_mutated {
                active_part.timbre_curve = active_timbre_curve;
            }
        }

        // Sync loop state back to transport_state if edited in piano roll
        self.transport_state.loop_enabled = self.piano_roll_state.loop_enabled;
        self.transport_state.loop_start_ms = self.piano_roll_state.loop_start_ms;
        self.transport_state.loop_end_ms = self.piano_roll_state.loop_end_ms;

        if let Some(t) = scrubbed_t {
            if self.piano_roll_state.is_playing {
                self.stop_audio();
            }
            self.piano_roll_state.playhead_ms = t;
            self.playback_start_offset_ms = t;
        }

        // Dispara sound preview imediato em tempo real ao segurar ou desenhar notas e clicar nas teclas do piano
        if let Some(freq) = preview_freq {
            if freq > 15.0 && freq < 20_000.0 {
                self.audio_player.play_note_preview(freq);
            }
        } else if !ui.input(|i| i.pointer.primary_down() || i.pointer.secondary_down()) {
            self.audio_player.stop_note_preview();
        }

        if before_changed {
            if let Some(snapshot) = piano_edit_snapshot.clone() {
                // Um novo gesto sempre substitui qualquer snapshot de um
                // clique anterior que não chegou a modificar o projeto.
                self.pending_edit_snapshot = Some(snapshot);
            }
        }

        // Keep one complete before state for native-property typing/drags,
        // including any neighbour changes made by overlap normalization.
        if self.piano_roll_state.property_project_snapshot.is_none() {
            if let Some((index, before)) = &self.piano_roll_state.property_edit_snapshot {
                let mut snapshot = self.project.clone();
                if let Some(note) = snapshot
                    .parts
                    .get_mut(part_idx)
                    .and_then(|part| part.notes.get_mut(*index))
                {
                    *note = before.clone();
                }
                self.piano_roll_state.property_project_snapshot = Some(Box::new(snapshot));
            }
        }
        if note_changed {
            if let Some(snapshot) = self.piano_roll_state.property_project_snapshot.take() {
                self.piano_roll_state.property_edit_snapshot = None;
                if !crate::gui::history::projects_equivalent(&snapshot, &self.project) {
                    self.undo_manager.push_state(*snapshot);
                    self.project.bump_revision();
                }
            } else if let Some(snapshot) = self.pending_edit_snapshot.take() {
                if !crate::gui::history::projects_equivalent(&snapshot, &self.project) {
                    self.undo_manager.push_state(snapshot);
                    self.project.bump_revision();
                }
            } else if let Some(snapshot) = piano_edit_snapshot {
                if !crate::gui::history::projects_equivalent(&snapshot, &self.project) {
                    self.undo_manager.push_state(snapshot);
                    self.project.bump_revision();
                }
            }
        }

        if note_changed || self.piano_roll_state.continuous_edit_dirty {
            let adjusting_consonant_timing =
                self.piano_roll_state.dragging_note_consonant.is_some()
                    || self
                        .piano_roll_state
                        .dragging_phoneme_handle
                        .is_some_and(|(_, kind, _, _)| kind == 2);
            if !adjusting_consonant_timing {
                self.ensure_default_portamento();
                if !self.config.workflow.allow_overlapping_notes {
                    self.resolve_note_overlaps();
                }
            }
            self.piano_roll_state.continuous_edit_dirty = false;
            self.is_dirty = true;
        }

        if let Some(action) = envelope_menu_action {
            match action {
                crate::gui::toolbar::EnvelopeMenuAction::Acpt => self.apply_envelope_acpt(),
                crate::gui::toolbar::EnvelopeMenuAction::P2P3 => self.apply_envelope_p2p3(),
                crate::gui::toolbar::EnvelopeMenuAction::P1P4 => self.apply_envelope_p1p4(),
                crate::gui::toolbar::EnvelopeMenuAction::Opt => self.apply_envelope_opt(),
                crate::gui::toolbar::EnvelopeMenuAction::Reset => self.apply_envelope_reset(),
            }
        }

        self.dispatch_editor_commands(ui.ctx());
        self.apply_piano_roll_batch_preview();
    }

    /// Single dispatch point for all `EditorCommand`s queued by piano roll
    /// subviews during the frame. Drains the queue in FIFO order so no
    /// transient boolean flags can linger across frames.
    pub(crate) fn dispatch_editor_commands(&mut self, ctx: &egui::Context) {
        use crate::gui::piano_roll::state::EditorCommand;

        for command in self.piano_roll_state.drain_commands() {
            match command {
                EditorCommand::Undo => {
                    self.apply_project_history(ctx, crate::gui::history::HistoryAction::Undo);
                }
                EditorCommand::Redo => {
                    self.apply_project_history(ctx, crate::gui::history::HistoryAction::Redo);
                }
                EditorCommand::Cut => self.cut_selected_notes(),
                EditorCommand::Copy => self.copy_selected_notes(),
                EditorCommand::Paste => self.paste_notes(),
                EditorCommand::OpenBatchLyrics => {
                    self.batch_lyrics_open = true;
                }
                EditorCommand::QuantizeSnap => self.quantize_positions(),
                EditorCommand::QuantizeDurations => self.quantize_durations(),
                EditorCommand::FixOverlaps => self.fix_overlapping_notes(),
                EditorCommand::Legato => self.legato_connect_notes(),
                EditorCommand::CleanPitchSuffixes => self.clean_pitch_suffixes_from_lyrics(),
                EditorCommand::RephonemizeAll => self.rephonemize_all_notes(),
                EditorCommand::RephonemizeNotes(indices) => {
                    if indices.is_empty() {
                        self.rephonemize_all_notes();
                    } else {
                        self.rephonemize_selected_notes(&indices);
                    }
                }
                EditorCommand::Humanize => self.humanize_selection(),
                EditorCommand::InvertRetrograde => self.invert_melody_retrograde(),
                EditorCommand::InvertIntervals => self.invert_melody_intervals(),
                EditorCommand::SelectOverlapping => self.select_overlapping_notes(),
                EditorCommand::SelectOutOfScale => self.select_out_of_scale_notes(),
                EditorCommand::AutoPitchAll => self.apply_autopitch_all(),
                EditorCommand::OpenAutoPitchWindow => {
                    self.autopitch_window_open = true;
                }
                EditorCommand::ExportSelectionAudio => self.export_selected_notes_audio(),
                EditorCommand::ClearSelectedRenderCache => {
                    let was_previewing = self.transport_is_active();
                    self.pause_audio();
                    crate::renderer::resampler_cache::clear_memory_cache();
                    let _ = crate::renderer::resampler_cache::clear_disk_cache();
                    self.piano_roll_state.phoneme_cache_hash = 0;
                    self.piano_roll_state.phoneme_cache.clear();
                    self.piano_roll_state.note_phonemes_cache.clear();
                    self.piano_roll_state.rendered_waveform_peaks.clear();
                    self.preview_waveform_cache_hash = 0;
                    self.transport_state.status_message = self
                        .config
                        .language
                        .tr(
                            "Cache das notas selecionadas limpo; renderização renovada",
                            "Selected-note cache cleared; render refreshed",
                        )
                        .to_string();
                    if was_previewing {
                        self.play_current_track();
                    }
                }
            }
        }
    }

    fn draw_mobile_settings(&mut self, ui: &mut egui::Ui) {
        let lang = self.config.language;
        let accent = self.config.theme.accent_c32();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .drag_to_scroll(true)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::new(0.0, 10.0);
                ui.add_space(8.0);

                ui.heading(lang.tr("⚙️ Ajustes & Preferências", "⚙️ Settings & Preferences"));
                ui.separator();

                // 1. Idioma
                ui.group(|ui| {
                    ui.label(
                        egui::RichText::new(
                            lang.tr("🌐 Idioma da Interface", "🌐 Interface Language"),
                        )
                        .strong(),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .selectable_label(
                                self.config.language == crate::config::AppLanguage::PtBr,
                                "Português (Brasil)",
                            )
                            .clicked()
                        {
                            self.config.language = crate::config::AppLanguage::PtBr;
                            self.persist_config();
                        }
                        if ui
                            .selectable_label(
                                self.config.language == crate::config::AppLanguage::EnUs,
                                "English (US)",
                            )
                            .clicked()
                        {
                            self.config.language = crate::config::AppLanguage::EnUs;
                            self.persist_config();
                        }
                    });
                });

                // 2. Tema
                ui.group(|ui| {
                    ui.label(
                        egui::RichText::new(lang.tr("🎨 Tema Visual", "🎨 Visual Theme")).strong(),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for preset in crate::gui::theme::ThemePreset::ALL {
                            let is_sel = self.config.theme.preset == preset;
                            if ui
                                .selectable_label(is_sel, preset.display_name_for(lang))
                                .clicked()
                            {
                                if preset != crate::gui::theme::ThemePreset::Custom {
                                    self.config.theme =
                                        crate::gui::theme::ThemeConfig::from_preset(preset);
                                } else {
                                    self.config.theme.preset = preset;
                                }
                                self.persist_config();
                            }
                        }
                    });
                });

                // 3. Audio & Motor
                ui.group(|ui| {
                    ui.label(
                        egui::RichText::new(lang.tr("🔊 Síntese & Áudio", "🔊 Synthesis & Audio"))
                            .strong(),
                    );
                    ui.label(format!(
                        "{}: {}",
                        lang.tr("Motor Resampler", "Resampler Engine"),
                        self.selected_resampler
                    ));
                    ui.label(format!(
                        "{}: {}",
                        lang.tr("Motor Wavtool", "Wavtool Engine"),
                        self.selected_wavtool
                    ));
                    ui.label(format!(
                        "{}: {} Hz",
                        lang.tr("Taxa de Amostragem", "Sample Rate"),
                        self.sample_rate
                    ));
                });

                // 4. Exportação Rápida
                ui.group(|ui| {
                    ui.label(
                        egui::RichText::new(lang.tr("💾 Exportação de Áudio", "💾 Audio Export"))
                            .strong(),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(lang.tr("Exportar WAV", "Export WAV")).clicked() {
                            self.export_wav();
                        }
                        if ui
                            .button(lang.tr("Opções de Exportação...", "Export Options..."))
                            .clicked()
                        {
                            self.export_options_dialog_open = true;
                        }
                    });
                });

                ui.add_space(8.0);
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(lang.tr(
                                "🔧 Abrir Painel de Preferências Completo",
                                "🔧 Open Full Preferences Panel",
                            ))
                            .size(13.0)
                            .strong()
                            .color(accent),
                        )
                        .min_size(egui::Vec2::new(ui.available_width(), 38.0)),
                    )
                    .clicked()
                {
                    self.preferences_window_open = true;
                }
            });
    }
}

#[cfg(test)]
mod editor_command_tests {
    use crate::gui::piano_roll::state::EditorCommand;
    use crate::project::model::UNote;
    use eframe::egui;

    #[test]
    fn editor_command_queue_preserves_fifo_order_and_drains_cleanly() {
        let mut state = crate::gui::piano_roll::PianoRollState::default();
        assert!(state.pending_commands.is_empty());

        state.push_command(EditorCommand::OpenBatchLyrics);
        state.push_command(EditorCommand::RephonemizeNotes(vec![0, 2]));
        state.push_command(EditorCommand::Undo);

        let drained = state.drain_commands();
        assert_eq!(
            drained,
            vec![
                EditorCommand::OpenBatchLyrics,
                EditorCommand::RephonemizeNotes(vec![0, 2]),
                EditorCommand::Undo,
            ]
        );
        assert!(state.pending_commands.is_empty());
        assert!(state.drain_commands().is_empty());
    }

    #[test]
    fn dispatch_editor_commands_executes_queued_actions_in_single_dispatch_point() {
        let mut app = crate::gui::voicebank_actions::tests::test_app();
        app.project.parts[0]
            .notes
            .push(UNote::new("ka", "C4", 120.0, 480.0));
        app.piano_roll_state.active_part_index = Some(0);
        app.piano_roll_state.selected_note_index = Some(0);
        app.piano_roll_state.selected_note_indices.insert(0);

        let ctx = egui::Context::default();
        app.piano_roll_state
            .push_command(EditorCommand::OpenBatchLyrics);
        app.piano_roll_state
            .push_command(EditorCommand::OpenAutoPitchWindow);
        app.piano_roll_state.push_command(EditorCommand::Copy);
        app.piano_roll_state.push_command(EditorCommand::Paste);

        app.dispatch_editor_commands(&ctx);

        assert!(app.piano_roll_state.pending_commands.is_empty());
        assert!(app.batch_lyrics_open);
        assert!(app.autopitch_window_open);
        assert_eq!(app.project.parts[0].notes.len(), 2);

        // Undo and Redo through the command queue restore cleanly.
        app.piano_roll_state.push_command(EditorCommand::Undo);
        app.dispatch_editor_commands(&ctx);
        assert_eq!(app.project.parts[0].notes.len(), 1);

        app.piano_roll_state.push_command(EditorCommand::Redo);
        app.dispatch_editor_commands(&ctx);
        assert_eq!(app.project.parts[0].notes.len(), 2);
    }

    #[test]
    fn idle_piano_roll_panel_frame_preserves_shared_vec_arcs() {
        let mut app = crate::gui::voicebank_actions::tests::test_app();
        app.project.parts[0]
            .notes
            .push(UNote::new("ka", "C4", 120.0, 480.0));
        app.piano_roll_state.active_part_index = Some(0);

        let snapshot = app.project.clone();
        app.undo_manager.push_state(snapshot.clone());

        let ctx = egui::Context::default();
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(1000.0, 700.0),
                )),
                ..Default::default()
            },
            |ctx| {
                app.update_editor_canvas(ctx);
            },
        );

        assert!(
            app.project.parts[0].notes.ptr_eq(&snapshot.parts[0].notes),
            "idle piano roll frame must not fork active notes SharedVec (parts_eq={}, timbre_eq={}, ann_eq={})",
            app.project.parts.ptr_eq(&snapshot.parts),
            app.project.parts[0].timbre_curve.ptr_eq(&snapshot.parts[0].timbre_curve),
            app.project.annotations.ptr_eq(&snapshot.annotations),
        );
        assert!(
            app.project.parts[0]
                .timbre_curve
                .ptr_eq(&snapshot.parts[0].timbre_curve),
            "idle piano roll frame must not fork timbre_curve SharedVec"
        );
        assert!(
            app.project.parts.ptr_eq(&snapshot.parts),
            "idle piano roll frame must not fork parts SharedVec"
        );
        assert!(
            app.project.annotations.ptr_eq(&snapshot.annotations),
            "idle piano roll frame must not fork annotations SharedVec"
        );
    }
}
