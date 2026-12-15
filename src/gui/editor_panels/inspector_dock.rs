use crate::gui::unified_panel::{draw_unified_panel, UnifiedPanelContext};
use crate::gui::KamafeuStudioApp;
use crate::project::model::UNote;
use crate::renderer::{PreviewTarget, ProjectRenderer, TrackRenderer};
use eframe::egui;

impl KamafeuStudioApp {
    pub(crate) fn draw_inspector_inner(&mut self, ui: &mut egui::Ui) {
        let inspector_tracks_before = self.project.tracks.clone();
        let inspector_master_before = self.project.master_fx.clone();
        let mut color_changed = false;
        if self.right_sidebar_tab == crate::gui::types::RightSidebarTab::SingerTrack {
            if let Some(vb) = self.voicebank.as_mut() {
                let colors: Vec<String> = vb.prefix_map.colors().map(str::to_string).collect();
                if colors.len() > 1 {
                    let mut selected = vb.prefix_map.selected_color().to_string();
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(
                                self.config.language.tr("Timbre padrão:", "Default timbre:"),
                            )
                            .size(9.5)
                            .color(self.config.theme.text_muted_c32()),
                        );
                        egui::ComboBox::from_id_salt("voicecolor_selector")
                            .selected_text(if selected.is_empty() {
                                self.config.language.tr("Neutro", "Neutral")
                            } else {
                                &selected
                            })
                            .show_ui(ui, |ui| {
                                for color in colors {
                                    let label = if color.is_empty() { "Default" } else { &color };
                                    color_changed |= ui
                                        .selectable_value(&mut selected, color.clone(), label)
                                        .changed();
                                }
                            });
                    });
                    if color_changed {
                        vb.prefix_map.select_color(&selected);
                    }
                }
            }
        }
        if color_changed {
            self.pause_audio();
            self.piano_roll_state.phoneme_cache_hash = 0;
        }
        let selected_indices = self.piano_roll_state.selected_note_indices.clone();
        let selected_idx = self.piano_roll_state.selected_note_index.or_else(|| {
            self.piano_roll_state
                .selected_note_indices
                .iter()
                .copied()
                .min()
        });
        self.sync_active_track_voicebank();
        let active_track = self.active_track_index;
        if self.project.parts.is_empty() {
            self.project
                .parts
                .push(crate::project::model::UVoicePart::new("Part 1", 0));
        }
        let part_idx = self
            .project
            .parts
            .iter()
            .position(|p| p.track_index == active_track)
            .unwrap_or(0);

        let mut preview_alias: Option<String> = None;
        let mut insert_alias: Option<String> = None;
        let selected_ruler_alias: Option<(String, String)> = None;
        let active_native_singer =
            self.project
                .tracks
                .get(self.active_track_index)
                .and_then(|track| {
                    let opt_path = track
                        .native_voicebank
                        .as_ref()
                        .and_then(|reference| reference.source_path_hint.clone())
                        .or_else(|| track.voicebank_path.clone())
                        .or_else(|| {
                            self.find_singer_path_by_name(&track.singer)
                                .map(|p| p.display().to_string())
                        });

                    if let Some(ref path_str) = opt_path {
                        let p = std::path::PathBuf::from(path_str);
                        if let Some(s) = self
                            .singers_list
                            .iter()
                            .find(|singer| {
                                singer.path == p
                                    || std::fs::canonicalize(&singer.path).ok()
                                        == std::fs::canonicalize(&p).ok()
                            })
                            .cloned()
                        {
                            return Some(s);
                        }
                        if let Some(s) = crate::oto::SingerScanner::inspect_singer_directory(&p) {
                            return Some(s);
                        }
                    }
                    if !track.singer.is_empty() {
                        if let Some(s) = self
                            .singers_list
                            .iter()
                            .find(|s| {
                                s.name == track.singer || s.name.eq_ignore_ascii_case(&track.singer)
                            })
                            .cloned()
                        {
                            return Some(s);
                        }
                    }
                    None
                });
        let active_track_info = self.project.tracks.get(self.active_track_index).map(|t| {
            (
                self.active_track_index,
                t.name.as_str(),
                t.color_rgb.unwrap_or([120, 160, 220]),
            )
        });
        let pointer_down = ui.input(|i| i.pointer.primary_down() || i.pointer.secondary_down());
        let mut notes_to_watch = selected_indices.clone();
        if let Some(index) = selected_idx {
            notes_to_watch.insert(index);
        }
        let watched_note_snapshots: Vec<_> = self
            .project
            .parts
            .get(part_idx)
            .map(|part| {
                notes_to_watch
                    .iter()
                    .filter_map(|index| part.notes.get(*index).map(|note| (*index, note.clone())))
                    .collect()
            })
            .unwrap_or_default();

        let formant_animation_allowed = self.animation_policy().allows_motion();

        let notes = &mut self.project.parts[part_idx].notes[..];

        let mut open_singers_gallery = false;
        let mut reload_singers_flag = false;
        let mut add_singers_dir_flag = false;
        let mut open_folder_picker = false;
        let mut singer_to_load: Option<std::path::PathBuf> = None;
        let phonemizer_before_panel = self.vocal_mode_params.phonemizer_mode;
        let inspector_persist_state_before = (
            self.config.singers_paths.clone(),
            self.vocal_mode_params.clone(),
            self.render_threads,
            self.selected_resampler.clone(),
            self.selected_wavtool.clone(),
            self.custom_resampler_path.clone(),
            self.custom_wavtool_path.clone(),
            self.config.discord_rpc_enabled,
        );

        let panel_actions = draw_unified_panel(
            ui,
            &mut UnifiedPanelContext {
                theme: &self.config.theme,
                lang: self.config.language,
                voicebank: self.voicebank.as_ref(),
                active_native_singer: active_native_singer.as_ref(),
                active_track_info,
                recent_voicebanks: &self.config.recent_voicebanks,
                singers_list: &self.singers_list,
                singer_search_query: &mut self.singer_search_query,
                singers_paths: &mut self.config.singers_paths,
                vocal_mode_params: &mut self.vocal_mode_params,
                selected_note_idx: selected_idx,
                notes,
                selected_indices: &selected_indices,
                selected_ruler_alias: selected_ruler_alias
                    .as_ref()
                    .map(|(alias, _)| alias.as_str()),
                active_tab: &mut self.right_sidebar_tab,
                phoneme_state: &mut self.phoneme_palette_state,
                render_threads: &mut self.render_threads,
                sample_rate: &mut self.sample_rate,
                selected_resampler: &mut self.selected_resampler,
                selected_wavtool: &mut self.selected_wavtool,
                custom_resampler_path: &mut self.custom_resampler_path,
                custom_wavtool_path: &mut self.custom_wavtool_path,
                discord_rpc_enabled: &mut self.config.discord_rpc_enabled,
                playhead_ms: self.piano_roll_state.playhead_ms,
                is_playing: self.piano_roll_state.is_playing,
                animate_controls: formant_animation_allowed,
            },
        );
        if let Some(opt_path) = panel_actions.load_voicebank {
            if let Some(p) = opt_path {
                singer_to_load = Some(p);
            } else {
                #[cfg(not(target_os = "android"))]
                {
                    if let Some(folder) = crate::dialogs::FileDialog::new().pick_folder() {
                        singer_to_load = Some(folder);
                    } else {
                        open_folder_picker = true;
                    }
                }
                #[cfg(target_os = "android")]
                {
                    open_folder_picker = true;
                }
            }
        }
        if panel_actions.add_singers_dir {
            add_singers_dir_flag = true;
        }
        if panel_actions.reload_singers {
            reload_singers_flag = true;
        }
        if panel_actions.open_gallery {
            open_singers_gallery = true;
        }
        if let Some(alias) = panel_actions.preview_phoneme {
            preview_alias = Some(alias);
        }
        if let Some(alias) = panel_actions.insert_phoneme {
            insert_alias = Some(alias);
        }

        if let Some(path) = singer_to_load {
            self.activate_singer_path(&path);
        }

        let mut diffsinger_settings_changed = false;
        let mut phoneme_ruler_visibility_changed = false;
        if let Some(track) = self.project.tracks.get_mut(self.active_track_index) {
            if let Some(path) = track.voicebank_path.as_deref() {
                let root = std::path::Path::new(path);
                if root.join("character.yaml").is_file()
                    && (root.join("dsconfig.yaml").is_file()
                        || root.join("configs/dsconfig.yaml").is_file())
                {
                    if let Ok(bank) = crate::voicebank::diffsinger::DiffSingerBank::inspect(root) {
                        if track.diffsinger_phonemizer.is_none() {
                            if bank.language_ids.contains_key("pt") {
                                track.diffsinger_language = Some("pt".into());
                                track.diffsinger_phonemizer = Some(crate::voicebank::diffsinger::DiffSingerPhonemizer::BrapaPhonetic);
                            } else {
                                track.diffsinger_phonemizer = Some(
                                    crate::voicebank::diffsinger::DiffSingerPhonemizer::Automatic,
                                );
                            }
                            self.piano_roll_state.show_phoneme_ruler = true;
                            self.config.layout.show_phoneme_ruler = true;
                            diffsinger_settings_changed = true;
                        }
                        ui.group(|ui| {
                            ui.label(egui::RichText::new("DiffSinger · faixa ativa").strong());
                            ui.label("Idioma");
                            egui::ComboBox::from_id_salt("diffsinger_language")
                                .selected_text(track.diffsinger_language.as_deref().unwrap_or("idioma"))
                                .show_ui(ui, |ui| for language in &bank.languages {
                                    diffsinger_settings_changed |= ui.selectable_value(&mut track.diffsinger_language, Some(language.clone()), language).changed();
                                });
                            if track.diffsinger_language.as_deref() == Some("pt") {
                                ui.label("Fonemizador DiffSinger");
                                egui::ComboBox::from_id_salt("diffsinger_phonemizer")
                                    .selected_text(match track.diffsinger_phonemizer.unwrap_or_default() {
                                        crate::voicebank::diffsinger::DiffSingerPhonemizer::Automatic => "G2P automático",
                                        crate::voicebank::diffsinger::DiffSingerPhonemizer::BrapaPhonetic => "BRAPA · fonético",
                                    })
                                    .show_ui(ui, |ui| {
                                        diffsinger_settings_changed |= ui.selectable_value(
                                            &mut track.diffsinger_phonemizer,
                                            Some(crate::voicebank::diffsinger::DiffSingerPhonemizer::BrapaPhonetic),
                                            "BRAPA · fonético",
                                        ).changed();
                                        diffsinger_settings_changed |= ui.selectable_value(
                                            &mut track.diffsinger_phonemizer,
                                            Some(crate::voicebank::diffsinger::DiffSingerPhonemizer::Automatic),
                                            "G2P automático",
                                        ).changed();
                                    });
                            }
                            egui::ComboBox::from_id_salt("diffsinger_speaker")
                                .selected_text(track.diffsinger_speaker.as_deref().unwrap_or("speaker"))
                                .show_ui(ui, |ui| for speaker in &bank.speakers {
                                    diffsinger_settings_changed |= ui.selectable_value(&mut track.diffsinger_speaker, Some(speaker.clone()), speaker).changed();
                                });
                            egui::ComboBox::from_id_salt("diffsinger_provider")
                                .selected_text(match track.diffsinger_provider.unwrap_or_default() {
                                    crate::voicebank::diffsinger::ExecutionProvider::Cpu => "CPU",
                                    crate::voicebank::diffsinger::ExecutionProvider::CoreMl => "CoreML",
                                })
                                .show_ui(ui, |ui| {
                                    diffsinger_settings_changed |= ui.selectable_value(&mut track.diffsinger_provider, Some(crate::voicebank::diffsinger::ExecutionProvider::Cpu), "CPU").changed();
                                    #[cfg(target_os = "macos")]
                                    {
                                        diffsinger_settings_changed |= ui.selectable_value(&mut track.diffsinger_provider, Some(crate::voicebank::diffsinger::ExecutionProvider::CoreMl), "CoreML").changed();
                                    }
                                });
                            let ruler_toggle = ui.checkbox(
                                &mut self.piano_roll_state.show_phoneme_ruler,
                                "Régua de phones",
                            );
                            phoneme_ruler_visibility_changed = ruler_toggle.changed();
                            ruler_toggle.on_hover_text(
                                "Arraste a divisão entre os phones para ajustar quanto tempo cada um ocupa na nota.",
                            );
                            if let Some(reason) = bank.diagnostic.as_deref() {
                                ui.colored_label(egui::Color32::LIGHT_RED, reason);
                            }
                        });
                    }
                }
            }
        }
        if diffsinger_settings_changed {
            self.is_dirty = true;
            self.piano_roll_state.phoneme_cache_hash = 0;
        }
        if phoneme_ruler_visibility_changed {
            self.config.layout.show_phoneme_ruler = self.piano_roll_state.show_phoneme_ruler;
            self.persist_config();
        }

        // The phonemizer selector lives in the sidebar, outside the note
        // editor's project snapshot. Invalidate phoneme previews immediately
        // when it changes so the next frame cannot keep showing aliases from
        // the previous family.
        if self.vocal_mode_params.phonemizer_mode != phonemizer_before_panel {
            if let Some(track) = self.project.tracks.get_mut(self.active_track_index) {
                track.phonemizer = Some(self.vocal_mode_params.phonemizer_mode);
            }
            self.piano_roll_state.phoneme_cache_hash = 0;
            self.piano_roll_state.phoneme_cache.clear();
            self.piano_roll_state.note_phonemes_cache.clear();
            self.is_dirty = true;
        }

        let watched_notes_changed = watched_note_snapshots.iter().any(|(index, before)| {
            self.project
                .parts
                .get(part_idx)
                .and_then(|part| part.notes.get(*index))
                != Some(before)
        });
        let inspector_settings_changed = inspector_tracks_before != self.project.tracks
            || inspector_master_before != self.project.master_fx;
        if watched_notes_changed || inspector_settings_changed {
            let snapshot = self.pending_edit_snapshot.take().unwrap_or_else(|| {
                let mut snapshot = self.project.clone();
                snapshot.tracks = inspector_tracks_before;
                snapshot.master_fx = inspector_master_before;
                if let Some(part) = snapshot.parts.get_mut(part_idx) {
                    for (index, before) in &watched_note_snapshots {
                        if let Some(note) = part.notes.get_mut(*index) {
                            *note = before.clone();
                        }
                    }
                }
                snapshot
            });
            if pointer_down || crate::gui::history::text_edit_has_focus(ui.ctx()) {
                self.pending_edit_snapshot = Some(snapshot);
            } else if self.project != snapshot {
                self.undo_manager.push_state(snapshot);
                self.piano_roll_state.phoneme_cache.clear();
                self.piano_roll_state.note_phonemes_cache.clear();
            }
            self.is_dirty = true;
        } else if !pointer_down
            && !crate::gui::history::text_edit_has_focus(ui.ctx())
            && !self.fx_rack_dialog_state.pointer_down
            && !self.fx_rack_dialog_state.text_input_active
        {
            if let Some(snapshot) = self.pending_edit_snapshot.take() {
                if self.project != snapshot {
                    self.undo_manager.push_state(snapshot);
                    self.piano_roll_state.phoneme_cache.clear();
                    self.piano_roll_state.note_phonemes_cache.clear();
                }
            }
        }

        if open_folder_picker {
            self.folder_picker_open = true;
        }

        if add_singers_dir_flag {
            #[cfg(not(target_os = "android"))]
            if let Some(folder) = crate::dialogs::FileDialog::new().pick_folder() {
                if !self.config.singers_paths.contains(&folder) {
                    self.config.singers_paths.push(folder);
                    self.reload_singers();
                }
            } else {
                self.folder_picker_open = true;
            }
            #[cfg(target_os = "android")]
            {
                self.folder_picker_open = true;
            }
        }

        if reload_singers_flag {
            self.reload_singers();
        }

        if open_singers_gallery {
            self.singers_gallery_window_open = true;
        }

        let inspector_persist_state_after = (
            self.config.singers_paths.clone(),
            self.vocal_mode_params.clone(),
            self.render_threads,
            self.selected_resampler.clone(),
            self.selected_wavtool.clone(),
            self.custom_resampler_path.clone(),
            self.custom_wavtool_path.clone(),
            self.config.discord_rpc_enabled,
        );
        // The inspector is drawn every frame. Persist only when one of its
        // settings actually changed, otherwise each frame forces a config
        // serialization, file sync, and atomic rename on the UI thread.
        if inspector_persist_state_after != inspector_persist_state_before {
            let wavtool_changed = inspector_persist_state_after.4
                != inspector_persist_state_before.4
                || inspector_persist_state_after.6 != inspector_persist_state_before.6;
            if inspector_persist_state_after.3 != inspector_persist_state_before.3
                || inspector_persist_state_after.5 != inspector_persist_state_before.5
                || wavtool_changed
            {
                // Engine selection or path changed: cancel active background
                // synthesis so the refreshed waveform uses the new driver.
                if let Some(cancel) = self.preview_waveform_cancel.take() {
                    cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                self.preview_waveform_rx = None;
                self.preview_waveform_pending = None;
                self.preview_waveform_cache_hash = 0;
                self.piano_roll_state.waveform_rendering = false;
            }
            if wavtool_changed {
                self.transport_state.status_message = format!(
                    "Wavtool ativo: {}. A seleção vale para a próxima reprodução ou exportação.",
                    self.selected_wavtool
                );
            }
            self.persist_config();
        }

        if let Some(alias) = preview_alias {
            let mut played = false;
            if let (Some(note_index), Some(vb)) = (selected_idx, self.voicebank.as_ref()) {
                let previews_selected_note = self
                    .project
                    .parts
                    .get(part_idx)
                    .and_then(|part| part.notes.get(note_index))
                    .is_some_and(|note| note.lyric == alias);
                if !previews_selected_note {
                    // A palette alias that is not the selected note remains a
                    // direct sample preview; never render unrelated music.
                } else {
                    let resampler = self.create_resampler_driver();
                    let wavtool = self.create_wavtool_driver();
                    let mut options = self.vocal_mode_params.clone();
                    options.resampler_instances = self.config.dsp.resampler_instances.max(1);
                    let preview = ProjectRenderer::render_preview_target_with_drivers(
                        &self.project,
                        vb,
                        self.sample_rate,
                        PreviewTarget::Note {
                            part_index: part_idx,
                            note_index,
                        },
                        resampler.as_ref(),
                        wavtool.as_ref(),
                        &options,
                        None,
                        None,
                    );
                    if preview.error.is_none() && !preview.samples.is_empty() {
                        self.audio_player
                            .play_samples(preview.samples, preview.sample_rate);
                        played = true;
                    }
                }
            }
            if let Some(ref vb) = self.voicebank {
                if !played {
                    if let Some(entry) = vb
                        .find_entry(&alias, "C4")
                        .or_else(|| vb.find_entry(&alias, "A3"))
                    {
                        let wav_path = vb.root_path.join(&entry.wav_filename);
                        if let Ok((samples, sr)) = TrackRenderer::load_wav_samples(&wav_path) {
                            let max_s = (sr as usize).min(samples.len());
                            self.audio_player
                                .play_samples(samples[..max_s].to_vec(), sr);
                            played = true;
                        }
                    }
                }
            }
            if !played {
                self.preview_tone(440.0);
            }
        }

        if let Some(alias) = insert_alias {
            self.push_history();
            let playhead_ms = self.piano_roll_state.playhead_ms;
            let sel_idx = self.piano_roll_state.selected_note_index;
            let notes_mut = self.current_notes_mut();
            if let Some(idx) = sel_idx {
                if idx < notes_mut.len() {
                    notes_mut[idx].lyric = alias;
                }
            } else {
                let new_note = UNote::new(&alias, "C4", playhead_ms, 400.0);
                notes_mut.push(new_note);
            }
        }
    }
}
