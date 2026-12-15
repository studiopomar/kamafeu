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
                if snapshot != self.project {
                    self.undo_manager.push_state(snapshot);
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
        let (parts_before, active_and_after) = self.project.parts.split_at_mut(part_idx);
        let (active_part, parts_after) = active_and_after
            .split_first_mut()
            .expect("active piano roll part exists");
        let active_part_position_ms = active_part.position_ms;
        let secondary_parts: Vec<_> = parts_before
            .iter()
            .chain(parts_after.iter())
            .filter(|part| part.track_index != active_track)
            .collect();
        let active_notes = &mut active_part.notes;
        let active_timbre_curve = &mut active_part.timbre_curve;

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
            &mut self.piano_roll_state.active_tool,
            &mut self.piano_roll_state.pitch_sub_tool,
            &mut self.piano_roll_state.chord_quality,
            &mut self.piano_roll_state.active_annotation_tool,
            &mut self.piano_roll_state.annotation_text,
            &mut self.piano_roll_state.annotation_font_monospace,
            &mut self.piano_roll_state.annotation_font_size,
            &mut self.piano_roll_state.annotation_next_number,
            &mut self.piano_roll_state.annotation_countdown_bars,
            &mut self.piano_roll_state.active_annotation_color,
            &mut self.piano_roll_state.active_annotation_width,
            &mut self.piano_roll_state.request_undo,
            &mut self.piano_roll_state.show_envelope_handles,
            &mut self.transport_state.grid_snap,
            self.transport_state.bpm,
            self.piano_roll_state.px_per_ms,
        );

        let batch_grid_step = self
            .transport_state
            .grid_snap
            .step_ms_with_zoom(self.transport_state.bpm, self.piano_roll_state.px_per_ms)
            .unwrap_or(60_000.0 / self.transport_state.bpm / 4.0);
        crate::gui::piano_roll::batch_tools::draw_toolbar(
            ui,
            active_notes,
            &mut self.piano_roll_state,
            &self.config.theme,
            self.config.language,
            batch_grid_step,
        );

        draw_piano_roll(
            ui,
            active_notes,
            Some(active_timbre_curve),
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
                if *snapshot != self.project {
                    self.undo_manager.push_state(*snapshot);
                }
            } else if let Some(snapshot) = self.pending_edit_snapshot.take() {
                if snapshot != self.project {
                    self.undo_manager.push_state(snapshot);
                }
            } else if let Some(snapshot) = piano_edit_snapshot {
                if snapshot != self.project {
                    self.undo_manager.push_state(snapshot);
                }
            }
        }

        if note_changed || self.piano_roll_state.continuous_edit_dirty {
            let adjusting_consonant_timing = self
                .piano_roll_state
                .dragging_note_consonant
                .is_some()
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

        if self.piano_roll_state.request_undo {
            self.piano_roll_state.request_undo = false;
            self.apply_project_history(ui.ctx(), crate::gui::history::HistoryAction::Undo);
        }
        if self.piano_roll_state.request_redo {
            self.piano_roll_state.request_redo = false;
            self.apply_project_history(ui.ctx(), crate::gui::history::HistoryAction::Redo);
        }
        if self.piano_roll_state.request_cut {
            self.piano_roll_state.request_cut = false;
            self.cut_selected_notes();
        }
        if self.piano_roll_state.request_copy {
            self.piano_roll_state.request_copy = false;
            self.copy_selected_notes();
        }
        if self.piano_roll_state.request_paste {
            self.piano_roll_state.request_paste = false;
            self.paste_notes();
        }
        if self.piano_roll_state.request_batch_lyrics {
            self.piano_roll_state.request_batch_lyrics = false;
            self.batch_lyrics_open = true;
        }
        if self.piano_roll_state.request_quantize_snap {
            self.piano_roll_state.request_quantize_snap = false;
            self.quantize_positions();
        }
        if self.piano_roll_state.request_quantize_durations {
            self.piano_roll_state.request_quantize_durations = false;
            self.quantize_durations();
        }
        if self.piano_roll_state.request_fix_overlaps {
            self.piano_roll_state.request_fix_overlaps = false;
            self.fix_overlapping_notes();
        }
        if self.piano_roll_state.request_legato {
            self.piano_roll_state.request_legato = false;
            self.legato_connect_notes();
        }
        if self.piano_roll_state.request_clean_pitch_suffixes {
            self.piano_roll_state.request_clean_pitch_suffixes = false;
            self.clean_pitch_suffixes_from_lyrics();
        }
        if self.piano_roll_state.request_rephonemize {
            self.piano_roll_state.request_rephonemize = false;
            let target_indices = self
                .piano_roll_state
                .request_rephonemize_note_indices
                .take()
                .unwrap_or_default();
            if target_indices.is_empty() {
                self.rephonemize_all_notes();
            } else {
                self.rephonemize_selected_notes(&target_indices);
            }
        }
        if self.piano_roll_state.request_humanize {
            self.piano_roll_state.request_humanize = false;
            self.humanize_selection();
        }
        if self.piano_roll_state.request_invert_retrograde {
            self.piano_roll_state.request_invert_retrograde = false;
            self.invert_melody_retrograde();
        }
        if self.piano_roll_state.request_invert_intervals {
            self.piano_roll_state.request_invert_intervals = false;
            self.invert_melody_intervals();
        }
        if self.piano_roll_state.request_select_overlapping {
            self.piano_roll_state.request_select_overlapping = false;
            self.select_overlapping_notes();
        }
        if self.piano_roll_state.request_select_out_of_scale {
            self.piano_roll_state.request_select_out_of_scale = false;
            self.select_out_of_scale_notes();
        }
        if self.piano_roll_state.request_autopitch_all {
            self.piano_roll_state.request_autopitch_all = false;
            self.apply_autopitch_all();
        }
        if self.piano_roll_state.request_autopitch_window {
            self.piano_roll_state.request_autopitch_window = false;
            self.autopitch_window_open = true;
        }
        if self.piano_roll_state.request_export_selection_audio {
            self.piano_roll_state.request_export_selection_audio = false;
            self.export_selected_notes_audio();
        }
        if self.piano_roll_state.request_clear_selected_render_cache {
            self.piano_roll_state.request_clear_selected_render_cache = false;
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
        self.apply_piano_roll_batch_preview();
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
