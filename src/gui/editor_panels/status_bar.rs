use crate::gui::KamafeuStudioApp;
use eframe::egui::{self, Frame, TopBottomPanel};

impl KamafeuStudioApp {
    pub(super) fn draw_project_harmony(&self, ui: &mut egui::Ui) {
        let names = [
            "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
        ];
        let mut pitch_classes = std::collections::BTreeSet::new();
        let mut note_count = 0usize;
        for part in &self.project.parts {
            for note in &part.notes {
                if let Ok(midi) = note.pitch.parse::<u8>() {
                    pitch_classes.insert(midi % 12);
                    note_count += 1;
                } else if let Some(midi) = crate::dsp::pitch::note_name_to_midi(&note.pitch) {
                    pitch_classes.insert(midi as u8 % 12);
                    note_count += 1;
                }
            }
        }
        ui.label(
            egui::RichText::new(
                self.config
                    .language
                    .tr("Leitura das notas do projeto", "Project note analysis"),
            )
            .strong(),
        );
        if note_count == 0 {
            ui.label(
                self.config
                    .language
                    .tr("Sem notas analisáveis", "No analyzable notes"),
            );
            return;
        }
        ui.label(format!(
            "{}: {}",
            self.config
                .language
                .tr("Classes de altura", "Pitch classes"),
            pitch_classes
                .iter()
                .map(|pc| names[*pc as usize])
                .collect::<Vec<_>>()
                .join(" · ")
        ));
        ui.label(format!(
            "{note_count} {} · {}",
            self.config
                .language
                .tr("notas no projeto", "notes in project"),
            self.config.language.tr(
                "Resumo harmônico não altera o projeto",
                "Harmony summary does not modify the project"
            )
        ));
    }

    /// VS Code-style global status bar at the bottom of the window showing
    /// render status (clickable to open the render log), current note selection,
    /// cursor/playhead time, and active singer/engine.
    pub(super) fn draw_global_status_bar(&mut self, ctx: &egui::Context) {
        let lang = self.config.language;
        let theme = &self.config.theme;
        let bg = theme.bg_header_c32();
        let border = egui::Stroke::new(0.8_f32, theme.grid_line_sub_c32());
        let muted = theme.text_muted_c32();
        let text_primary = theme.text_primary_c32();
        let accent = theme.accent_c32();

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
            is_exporting: self.render_task_kind == Some(crate::gui::RenderTaskKind::Export),
            language: lang,
            title: &self.render_status_title,
            message: &self.transport_state.status_message,
            engine: &self.selected_resampler,
            total_duration_ms,
            has_error: self.transport_state.status_message.starts_with("Erro")
                || self.transport_state.status_message.starts_with("Error"),
        };

        let (badge_label, detail_text, progress, is_error) =
            crate::gui::piano_roll::minimap::summarize_playback_status(
                playback_status,
                self.piano_roll_state.playhead_ms,
            );

        // Selection summary
        let active_track = self.active_track_index;
        let part_notes = self
            .project
            .parts
            .iter()
            .find(|p| p.track_index == active_track)
            .or_else(|| self.project.parts.first())
            .map(|p| p.notes.as_slice())
            .unwrap_or(&[]);
        let sel_count = self.piano_roll_state.selected_note_indices.len();
        let selection_summary = if sel_count > 1 {
            format!(
                "{sel_count} {}",
                lang.tr("notas selecionadas", "notes selected")
            )
        } else if let Some(idx) = self.piano_roll_state.selected_note_index.or_else(|| {
            self.piano_roll_state
                .selected_note_indices
                .iter()
                .copied()
                .next()
        }) {
            if let Some(note) = part_notes.get(idx) {
                format!(
                    "{} \"{}\" ({:.0} ms)",
                    note.pitch, note.lyric, note.duration_ms
                )
            } else {
                lang.tr("1 nota selecionada", "1 note selected").to_string()
            }
        } else {
            lang.tr("Sem seleção", "No selection").to_string()
        };

        // Cursor time & bar.beat
        let playhead_ms = self.piano_roll_state.playhead_ms.max(0.0);
        let beat_ms = (60_000.0 / self.project.bpm.max(1.0)).max(1.0);
        let num = self.project.time_signature_numerator.max(1) as f64;
        let total_beats = playhead_ms / beat_ms;
        let bar = (total_beats / num).floor() as usize + 1;
        let beat = (total_beats % num).floor() as usize + 1;
        let mins = (playhead_ms / 60_000.0).floor() as u64;
        let secs = (playhead_ms % 60_000.0) / 1000.0;
        let cursor_summary = format!(
            "{} {mins:02}:{secs:06.3} · {}.{}",
            lang.tr("Cursor", "Cursor"),
            bar,
            beat
        );

        let singer_name = self
            .project
            .tracks
            .get(active_track)
            .filter(|t| !t.singer.is_empty())
            .map(|t| t.singer.as_str())
            .or_else(|| {
                (!self.transport_state.voicebank_name.is_empty())
                    .then_some(self.transport_state.voicebank_name.as_str())
            })
            .unwrap_or_else(|| lang.tr("Sem cantor", "No singer"));
        let engine_summary = if self.selected_resampler.is_empty() {
            singer_name.to_string()
        } else {
            format!("{singer_name} · {}", self.selected_resampler)
        };

        let mut toggle_log = false;
        TopBottomPanel::bottom("global_status_bar")
            .exact_height(22.0)
            .frame(
                Frame::none()
                    .fill(bg)
                    .stroke(border)
                    .inner_margin(egui::Margin::symmetric(8.0, 2.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
                    let badge_color = if is_error {
                        ui.visuals().error_fg_color
                    } else if playback_status.is_rendering {
                        accent
                    } else {
                        muted
                    };
                    let status_btn = egui::Button::new(
                        egui::RichText::new(format!("● {badge_label}"))
                            .size(9.5)
                            .strong()
                            .color(badge_color),
                    )
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(egui::Stroke::NONE)
                    .min_size(egui::vec2(54.0, 18.0));
                    if ui
                        .add(status_btn)
                        .on_hover_text(lang.tr(
                            "Clique para abrir/fechar o console de renderização",
                            "Click to toggle render console",
                        ))
                        .clicked()
                    {
                        toggle_log = true;
                    }

                    if playback_status.is_rendering {
                        let frac = progress.unwrap_or(0.0).clamp(0.0, 1.0);
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .desired_width(72.0)
                                .desired_height(6.0),
                        );
                        ui.label(
                            egui::RichText::new(format!("{:.0}%", frac * 100.0))
                                .monospace()
                                .size(9.0)
                                .color(accent),
                        );
                    }

                    ui.label(
                        egui::RichText::new(&detail_text)
                            .size(9.5)
                            .color(if is_error {
                                ui.visuals().error_fg_color
                            } else {
                                text_primary
                            }),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                        ui.label(
                            egui::RichText::new(&cursor_summary)
                                .monospace()
                                .size(9.5)
                                .color(text_primary),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new(&selection_summary)
                                .size(9.5)
                                .color(if sel_count > 0 { accent } else { muted }),
                        );
                        ui.separator();
                        ui.label(egui::RichText::new(&engine_summary).size(9.5).color(muted));
                    });
                });
            });

        if toggle_log {
            self.render_log_window_open = !self.render_log_window_open;
        }
    }
}
