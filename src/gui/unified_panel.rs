mod engine;
pub mod formant_chart;
mod note;
mod phonemes;
mod singer;

use crate::gui::phoneme_palette::PhonemePaletteState;
use crate::gui::theme::ThemeConfig;
use crate::gui::types::RightSidebarTab;
use crate::oto::Voicebank;
use crate::project::model::UNote;
pub use crate::renderer::RenderOptions as VocalModeParams;
use eframe::egui::{self, Color32, Frame, Pos2, Rect, RichText, Rounding, Stroke, Vec2};
use std::path::PathBuf;

pub fn draw_unified_panel(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    voicebank: Option<&Voicebank>,
    active_native_singer: Option<&crate::oto::SingerInfo>,
    active_track_info: Option<(usize, &str, [u8; 3])>,
    recent_voicebanks: &[PathBuf],
    singers_list: &[crate::oto::SingerInfo],
    singer_search_query: &mut String,
    singers_paths: &mut Vec<PathBuf>,
    vocal_mode_params: &mut VocalModeParams,
    selected_note_idx: Option<usize>,
    notes: &mut [UNote],
    selected_indices: &std::collections::HashSet<usize>,
    selected_ruler_alias: Option<&str>,
    active_tab: &mut RightSidebarTab,
    phoneme_state: &mut PhonemePaletteState,
    render_threads: &mut u32,
    sample_rate: &mut u32,
    selected_resampler: &mut String,
    selected_wavtool: &mut String,
    custom_resampler_path: &mut Option<PathBuf>,
    custom_wavtool_path: &mut Option<PathBuf>,
    discord_rpc_enabled: &mut bool,
    playhead_ms: f64,
    is_playing: bool,
    animate_controls: bool,
    on_load_vb: &mut dyn FnMut(Option<PathBuf>),
    on_add_singers_dir: &mut dyn FnMut(),
    on_reload_singers: &mut dyn FnMut(),
    on_open_gallery: &mut dyn FnMut(),
    on_preview_phoneme: &mut dyn FnMut(&str),
    on_insert_phoneme: &mut dyn FnMut(&str),
    on_edit_phoneme: &mut dyn FnMut(&str),
    on_edit_selected_ruler_alias: &mut dyn FnMut(),
) {
    let compact = !crate::gui::touch_first_layout(ui.ctx());
    ui.vertical(|ui| {
        draw_context_header(
            ui,
            theme,
            lang,
            voicebank,
            active_native_singer,
            active_track_info,
            selected_note_idx,
            selected_indices,
            selected_ruler_alias,
            compact,
        );
        ui.add_space(4.0);

        draw_group_tabs(ui, theme, lang, active_tab);
        ui.add_space(5.0);

        egui::ScrollArea::vertical()
            .id_salt("unified_inspector_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                draw_pinned_formant_editor(
                    ui,
                    theme,
                    lang,
                    voicebank,
                    selected_note_idx,
                    notes,
                    selected_ruler_alias,
                    selected_resampler,
                    playhead_ms,
                    is_playing,
                    animate_controls,
                );
                ui.add_space(7.0);

                match inspector_group(*active_tab) {
                    InspectorGroup::Track => {
                        draw_group_description(ui, theme, lang, InspectorGroup::Track, *active_tab);
                        singer::draw(
                            ui,
                            theme,
                            lang,
                            voicebank,
                            active_native_singer,
                            active_track_info,
                            recent_voicebanks,
                            singers_list,
                            singer_search_query,
                            singers_paths,
                            vocal_mode_params,
                            on_load_vb,
                            on_add_singers_dir,
                            on_reload_singers,
                            on_open_gallery,
                        );
                    }
                    InspectorGroup::Note => {
                        draw_subtabs(ui, theme, lang, active_tab, InspectorGroup::Note);
                        draw_group_description(ui, theme, lang, InspectorGroup::Note, *active_tab);
                        if *active_tab == RightSidebarTab::Phonemes {
                            phonemes::draw(
                                ui,
                                theme,
                                lang,
                                voicebank,
                                phoneme_state,
                                on_preview_phoneme,
                                on_insert_phoneme,
                                on_edit_phoneme,
                            );
                            draw_note_page(
                                ui,
                                note::NoteInspectorSection::Phonemes,
                                theme,
                                lang,
                                voicebank,
                                vocal_mode_params.phonemizer_mode,
                                selected_note_idx,
                                notes,
                                selected_indices,
                                selected_ruler_alias,
                                selected_resampler,
                                selected_wavtool,
                                &vocal_mode_params.flags,
                                on_edit_selected_ruler_alias,
                            );
                        } else {
                            draw_note_page(
                                ui,
                                note::NoteInspectorSection::Note,
                                theme,
                                lang,
                                voicebank,
                                vocal_mode_params.phonemizer_mode,
                                selected_note_idx,
                                notes,
                                selected_indices,
                                selected_ruler_alias,
                                selected_resampler,
                                selected_wavtool,
                                &vocal_mode_params.flags,
                                on_edit_selected_ruler_alias,
                            );
                        }
                    }
                    InspectorGroup::Expression => {
                        draw_subtabs(ui, theme, lang, active_tab, InspectorGroup::Expression);
                        draw_group_description(
                            ui,
                            theme,
                            lang,
                            InspectorGroup::Expression,
                            *active_tab,
                        );
                        let page = if *active_tab == RightSidebarTab::Envelope {
                            note::NoteInspectorSection::Envelope
                        } else {
                            note::NoteInspectorSection::Expressions
                        };
                        draw_note_page(
                            ui,
                            page,
                            theme,
                            lang,
                            voicebank,
                            vocal_mode_params.phonemizer_mode,
                            selected_note_idx,
                            notes,
                            selected_indices,
                            selected_ruler_alias,
                            selected_resampler,
                            selected_wavtool,
                            &vocal_mode_params.flags,
                            on_edit_selected_ruler_alias,
                        );
                    }
                    InspectorGroup::Engine => {
                        draw_group_description(
                            ui,
                            theme,
                            lang,
                            InspectorGroup::Engine,
                            *active_tab,
                        );
                        engine::draw(
                            ui,
                            theme,
                            lang,
                            render_threads,
                            sample_rate,
                            selected_resampler,
                            selected_wavtool,
                            &mut vocal_mode_params.flags,
                            custom_resampler_path,
                            custom_wavtool_path,
                            discord_rpc_enabled,
                        );
                    }
                }
            });
    });
}

fn draw_context_header(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    voicebank: Option<&Voicebank>,
    active_native_singer: Option<&crate::oto::SingerInfo>,
    active_track_info: Option<(usize, &str, [u8; 3])>,
    selected_note_idx: Option<usize>,
    selected_indices: &std::collections::HashSet<usize>,
    selected_ruler_alias: Option<&str>,
    compact: bool,
) {
    let singer = active_native_singer
        .map(|s| s.name.as_str())
        .or_else(|| voicebank.map(|vb| vb.name.as_str()))
        .unwrap_or_else(|| lang.tr("Cantor padrão", "Default singer"));

    ui.horizontal_wrapped(|ui| {
        if let Some((_t_idx, t_name, t_color)) = active_track_info {
            let rgb = egui::Color32::from_rgb(t_color[0], t_color[1], t_color[2]);
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
            ui.painter().circle_filled(dot_rect.center(), 4.0, rgb);
            ui.label(
                RichText::new(t_name)
                    .size(if compact { 10.5 } else { 11.0 })
                    .strong()
                    .color(theme.text_primary_c32()),
            );
            ui.label(RichText::new("·").size(10.0).color(theme.text_muted_c32()));
        }
        ui.label(
            RichText::new(singer)
                .size(if compact { 10.0 } else { 10.5 })
                .color(theme.text_muted_c32()),
        );
    });

    ui.add_space(2.0);
    let context = if selected_indices.len() > 1 {
        format!(
            "{} {} · {}",
            selected_indices.len(),
            lang.tr("notas", "notes"),
            lang.tr("edição em grupo", "group edit")
        )
    } else if selected_note_idx.is_some() {
        lang.tr("Nota selecionada", "Selected note").to_string()
    } else {
        lang.tr("Nenhuma nota selecionada", "No note selected")
            .to_string()
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(context)
                .size(9.5)
                .color(theme.text_muted_c32()),
        );
        if let Some(alias) = selected_ruler_alias {
            ui.label(RichText::new("·").size(9.5).color(theme.text_muted_c32()));
            ui.label(
                RichText::new(alias)
                    .size(9.5)
                    .color(theme.accent_soft_c32()),
            );
        }
    });
    ui.add_space(4.0);
    ui.separator();
}

#[allow(clippy::too_many_arguments)]
fn draw_note_page(
    ui: &mut egui::Ui,
    page: note::NoteInspectorSection,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    voicebank: Option<&Voicebank>,
    global_phonemizer_mode: crate::phonemizer::PhonemizerMode,
    selected_note_idx: Option<usize>,
    notes: &mut [UNote],
    selected_indices: &std::collections::HashSet<usize>,
    selected_ruler_alias: Option<&str>,
    selected_resampler: &mut String,
    selected_wavtool: &mut String,
    inherited_flags: &str,
    on_edit_selected_ruler_alias: &mut dyn FnMut(),
) {
    note::draw(
        ui,
        page,
        theme,
        lang,
        voicebank,
        global_phonemizer_mode,
        selected_note_idx,
        notes,
        selected_indices,
        selected_ruler_alias,
        selected_resampler,
        selected_wavtool,
        inherited_flags,
        on_edit_selected_ruler_alias,
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InspectorGroup {
    Track,
    Note,
    Expression,
    Engine,
}

fn inspector_group(section: RightSidebarTab) -> InspectorGroup {
    match section {
        RightSidebarTab::SingerTrack => InspectorGroup::Track,
        RightSidebarTab::Note | RightSidebarTab::Phonemes => InspectorGroup::Note,
        RightSidebarTab::Expressions | RightSidebarTab::Envelope => InspectorGroup::Expression,
        RightSidebarTab::Engine => InspectorGroup::Engine,
    }
}

fn draw_group_tabs(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    active_tab: &mut RightSidebarTab,
) {
    let groups = [
        InspectorGroup::Track,
        InspectorGroup::Note,
        InspectorGroup::Expression,
        InspectorGroup::Engine,
    ];
    ui.columns(4, |columns| {
        for (column, group) in groups.into_iter().enumerate() {
            let column_ui = &mut columns[column];
            let selected = inspector_group(*active_tab) == group;
            let label = group_label(group, lang);
            let text_color = if selected {
                theme.text_primary_c32()
            } else {
                theme.text_muted_c32()
            };
            let response = Frame::none()
                .inner_margin(egui::Margin::symmetric(4.0, 4.0))
                .show(column_ui, |ui| {
                    ui.add_sized(
                        [ui.available_width(), 18.0],
                        egui::Label::new(
                            RichText::new(label).size(10.0).strong().color(text_color),
                        )
                        .sense(egui::Sense::click()),
                    )
                })
                .inner
                .on_hover_text(group_description(group, group_default_section(group), lang));
            if selected {
                let indicator = Rect::from_min_max(
                    Pos2::new(response.rect.left() + 4.0, response.rect.bottom() + 1.0),
                    Pos2::new(response.rect.right() - 4.0, response.rect.bottom() + 2.5),
                );
                column_ui.painter().rect_filled(
                    indicator,
                    Rounding::same(1.0),
                    theme.accent_soft_c32(),
                );
            }
            if response.clicked() {
                *active_tab = group_default_section(group);
            }
        }
    });
}

fn draw_subtabs(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    active_tab: &mut RightSidebarTab,
    group: InspectorGroup,
) {
    let choices: &[(RightSidebarTab, &str, &str)] = match group {
        InspectorGroup::Note => &[
            (RightSidebarTab::Note, "Propriedades", "Properties"),
            (RightSidebarTab::Phonemes, "Fonemas", "Phonemes"),
        ],
        InspectorGroup::Expression => &[
            (RightSidebarTab::Expressions, "Controles", "Controls"),
            (
                RightSidebarTab::Envelope,
                "Envelope e vibrato",
                "Envelope & vibrato",
            ),
        ],
        _ => return,
    };
    ui.horizontal_wrapped(|ui| {
        for (tab, pt, en) in choices {
            let selected = *active_tab == *tab;
            let label = lang.tr(pt, en);
            let color = if selected {
                theme.text_primary_c32()
            } else {
                theme.text_muted_c32()
            };
            let response =
                ui.selectable_label(selected, RichText::new(label).size(9.5).color(color));
            if response.clicked() {
                *active_tab = *tab;
            }
        }
    });
    ui.add_space(5.0);
    ui.separator();
    ui.add_space(5.0);
}

fn group_label(group: InspectorGroup, lang: crate::config::AppLanguage) -> &'static str {
    match group {
        InspectorGroup::Track => lang.tr("Faixa", "Track"),
        InspectorGroup::Note => lang.tr("Nota", "Note"),
        InspectorGroup::Expression => lang.tr("Expressão", "Expression"),
        InspectorGroup::Engine => lang.tr("Motor", "Engine"),
    }
}

fn group_default_section(group: InspectorGroup) -> RightSidebarTab {
    match group {
        InspectorGroup::Track => RightSidebarTab::SingerTrack,
        InspectorGroup::Note => RightSidebarTab::Note,
        InspectorGroup::Expression => RightSidebarTab::Expressions,
        InspectorGroup::Engine => RightSidebarTab::Engine,
    }
}

fn group_description(
    group: InspectorGroup,
    section: RightSidebarTab,
    lang: crate::config::AppLanguage,
) -> &'static str {
    match (group, section) {
        (InspectorGroup::Track, _) => lang.tr(
            "Voicebank, autor e cantor ativo",
            "Voicebank, author and active singer",
        ),
        (InspectorGroup::Note, RightSidebarTab::Phonemes) => {
            lang.tr("Paleta e edição de alias", "Palette and alias editing")
        }
        (InspectorGroup::Note, _) => lang.tr(
            "Pitch, duração, dinâmica e articulação",
            "Pitch, duration, dynamics and articulation",
        ),
        (InspectorGroup::Expression, RightSidebarTab::Envelope) => lang.tr(
            "Fade, crossfade, portamento e vibrato",
            "Fade, crossfade, portamento and vibrato",
        ),
        (InspectorGroup::Expression, _) => lang.tr(
            "Dinâmica, timbre e articulação",
            "Dynamics, timbre and articulation",
        ),
        (InspectorGroup::Engine, _) => lang.tr(
            "Resampler, wavtool e perfil de áudio",
            "Resampler, wavtool and audio profile",
        ),
    }
}

fn draw_group_description(
    _ui: &mut egui::Ui,
    _theme: &ThemeConfig,
    _lang: crate::config::AppLanguage,
    _group: InspectorGroup,
    _section: RightSidebarTab,
) {
    // Group descriptions are now shown as hover tooltips on the 4 group tabs.
}

#[allow(clippy::too_many_arguments)]
fn draw_pinned_formant_editor(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    voicebank: Option<&Voicebank>,
    selected_note_idx: Option<usize>,
    notes: &mut [UNote],
    selected_ruler_alias: Option<&str>,
    selected_resampler: &str,
    playhead_ms: f64,
    is_playing: bool,
    animate_controls: bool,
) {
    if notes.is_empty() {
        return;
    }

    // Determine target note:
    // 1. If currently playing, prefer the note active under the playhead for live visualizer
    // 2. Otherwise prefer selected_note_idx
    // 3. Fallback to the note at/after playhead or first note
    let target_idx = if is_playing {
        notes
            .iter()
            .position(|n| {
                playhead_ms >= n.position_ms && playhead_ms < n.position_ms + n.duration_ms
            })
            .or(selected_note_idx.filter(|&idx| idx < notes.len()))
            .unwrap_or(0)
    } else if let Some(idx) = selected_note_idx.filter(|&idx| idx < notes.len()) {
        idx
    } else {
        notes
            .iter()
            .position(|n| {
                playhead_ms >= n.position_ms && playhead_ms < n.position_ms + n.duration_ms
            })
            .unwrap_or(0)
    };

    let note = &mut notes[target_idx];
    let lyric = note.lyric.clone();
    let pitch_str = note.pitch.clone();
    let query_alias = selected_ruler_alias.unwrap_or_else(|| lyric.trim());
    let consonant_ms = voicebank
        .and_then(|vb| {
            vb.find_mapped_entry(query_alias, &pitch_str)
                .map(|e| e.consonant)
        })
        .unwrap_or(50.0);

    let pb_state = formant_chart::PlaybackFormantState {
        playhead_ms,
        is_playing,
        note_pos_ms: note.position_ms,
        note_dur_ms: note.duration_ms,
        consonant_ms,
    };

    let id = egui::Id::new("pinned_formant_editor_expanded");
    let is_open = ui.data_mut(|d| *d.get_temp_mut_or(id, true));

    let header_text = if is_playing {
        format!(
            "▶ {} · '{}' ({})",
            lang.tr("Formantes Ao Vivo", "Live Formants"),
            note.lyric,
            note.pitch
        )
    } else {
        format!(
            "{} · '{}' ({})",
            lang.tr("Vogal & Formantes", "Vowel & Formants"),
            note.lyric,
            note.pitch
        )
    };

    let header_col = if is_playing {
        Color32::from_rgb(112, 232, 192)
    } else {
        theme.accent_c32()
    };

    ui.horizontal(|ui| {
        let toggle_symbol = if is_open { "▼" } else { "▶" };
        if ui
            .button(RichText::new(toggle_symbol).size(10.0).color(header_col))
            .clicked()
        {
            ui.data_mut(|d| d.insert_temp(id, !is_open));
        }
        if ui
            .link(
                RichText::new(&header_text)
                    .strong()
                    .size(11.0)
                    .color(header_col),
            )
            .clicked()
        {
            ui.data_mut(|d| d.insert_temp(id, !is_open));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if (note.expressions.f1_ratio - 1.0).abs() > 0.02
                || (note.expressions.f2_ratio - 1.0).abs() > 0.02
                || (note.expressions.f3_ratio - 1.0).abs() > 0.02
                || note.expressions.nasality > 0.02
            {
                ui.label(
                    RichText::new(lang.tr("MODIFICADO", "MODIFIED"))
                        .size(8.5)
                        .monospace()
                        .color(Color32::from_rgb(245, 198, 92)),
                );
            }
        });
    });

    if is_open {
        ui.add_space(3.0);
        formant_chart::draw_vowel_formant_editor(
            ui,
            theme,
            lang,
            voicebank,
            query_alias,
            &pitch_str,
            selected_resampler,
            &mut note.expressions.f1_ratio,
            &mut note.expressions.f2_ratio,
            &mut note.expressions.f3_ratio,
            &mut note.expressions.nasality,
            &mut note.expressions.singers_formant,
            Some(pb_state),
            animate_controls,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{group_default_section, inspector_group, InspectorGroup};
    use crate::gui::types::RightSidebarTab;

    #[test]
    fn legacy_inspector_sections_map_to_the_four_visual_groups() {
        assert_eq!(
            inspector_group(RightSidebarTab::SingerTrack),
            InspectorGroup::Track
        );
        assert_eq!(inspector_group(RightSidebarTab::Note), InspectorGroup::Note);
        assert_eq!(
            inspector_group(RightSidebarTab::Phonemes),
            InspectorGroup::Note
        );
        assert_eq!(
            inspector_group(RightSidebarTab::Expressions),
            InspectorGroup::Expression
        );
        assert_eq!(
            inspector_group(RightSidebarTab::Envelope),
            InspectorGroup::Expression
        );
        assert_eq!(
            inspector_group(RightSidebarTab::Engine),
            InspectorGroup::Engine
        );
    }

    #[test]
    fn selecting_a_visual_group_opens_its_default_legacy_section() {
        assert_eq!(
            group_default_section(InspectorGroup::Track),
            RightSidebarTab::SingerTrack
        );
        assert_eq!(
            group_default_section(InspectorGroup::Note),
            RightSidebarTab::Note
        );
        assert_eq!(
            group_default_section(InspectorGroup::Expression),
            RightSidebarTab::Expressions
        );
        assert_eq!(
            group_default_section(InspectorGroup::Engine),
            RightSidebarTab::Engine
        );
    }
}
