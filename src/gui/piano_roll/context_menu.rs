use super::*;

fn phonemizer_targets(
    state: &PianoRollState,
    menu_idx: Option<usize>,
    note_count: usize,
) -> Vec<usize> {
    if !state.selected_note_indices.is_empty() {
        state
            .selected_note_indices
            .iter()
            .copied()
            .filter(|index| *index < note_count)
            .collect()
    } else if let Some(index) = menu_idx.filter(|index| *index < note_count) {
        vec![index]
    } else {
        Vec::new()
    }
}

fn phonemizer_mode_label(mode: crate::phonemizer::PhonemizerMode) -> String {
    let info = mode.info();
    format!("{} · {} · {}", info.language, info.name, mode.author())
}

const NOTE_CONTEXT_MAIN_WIDTH: f32 = 275.0;
const NOTE_CONTEXT_FLYOUT_WIDTH: f32 = 334.0;
const NOTE_CONTEXT_GAP: f32 = 6.0;

fn flyout_height(category: ContextMenuCategory) -> f32 {
    match category {
        ContextMenuCategory::Selection => 230.0,
        ContextMenuCategory::QuantizeGrade => 160.0,
        ContextMenuCategory::LyricsPhonemes => 170.0,
        ContextMenuCategory::Phonemizer => 410.0,
        ContextMenuCategory::MusicalTransform => 130.0,
        ContextMenuCategory::Expression => 175.0,
        ContextMenuCategory::Transpose => 160.0,
        ContextMenuCategory::AutoPitch => 380.0,
        ContextMenuCategory::Vibrato => 190.0,
    }
}

fn flyout_rect(anchor: Rect, screen: Rect, category: ContextMenuCategory) -> Rect {
    let size = Vec2::new(NOTE_CONTEXT_FLYOUT_WIDTH, flyout_height(category));
    let opens_left = anchor.right() + NOTE_CONTEXT_GAP + size.x > screen.right() - 10.0;
    let x = if opens_left {
        (anchor.left() - NOTE_CONTEXT_GAP - size.x).max(screen.left() + 10.0)
    } else {
        anchor.right() + NOTE_CONTEXT_GAP
    };
    let y = anchor.top().clamp(
        screen.top() + 10.0,
        (screen.bottom() - size.y - 10.0).max(screen.top() + 10.0),
    );
    Rect::from_min_size(Pos2::new(x, y), size)
}

pub(super) fn draw(
    ui: &mut egui::Ui,
    notes: &mut crate::project::SharedVec<UNote>,
    state: &mut PianoRollState,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    on_before_change: &mut dyn FnMut(),
    on_note_changed: &mut dyn FnMut(),
) {
    if let Some(menu_pos) = state.context_menu_pos {
        let mut close_menu = false;
        let mut trigger_note_changed = false;
        let mut menu_click_handled = false;
        state.context_menu_flyout_rect = None;

        let menu_idx_opt = state.context_menu_note_idx;
        let sel_count = if !state.selected_note_indices.is_empty() {
            state.selected_note_indices.len()
        } else if menu_idx_opt.is_some() {
            1
        } else {
            0
        };

        let screen_rect = ui.ctx().screen_rect();
        let mut safe_menu_pos = menu_pos;
        let total_w = NOTE_CONTEXT_MAIN_WIDTH;
        if safe_menu_pos.x + total_w > screen_rect.max.x - 10.0 {
            safe_menu_pos.x = (screen_rect.max.x - total_w - 10.0).max(10.0);
        }
        if safe_menu_pos.y + 440.0 > screen_rect.max.y - 10.0 {
            safe_menu_pos.y = (screen_rect.max.y - 440.0 - 10.0).max(10.0);
        }

        egui::Area::new(egui::Id::new("piano_roll_note_context_menu"))
            .fixed_pos(safe_menu_pos)
            .order(egui::Order::Tooltip)
            .show(ui.ctx(), |ui| {
                ui.scope(|ui| {
                    let mut visuals = ui.visuals().clone();
                    let theme_selection = visuals.selection.bg_fill;
                    let theme_accent = visuals.selection.stroke.color;
                    visuals.widgets.hovered.weak_bg_fill = theme_selection;
                    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, theme_accent);
                    visuals.widgets.hovered.rounding = visuals.window_rounding;
                    visuals.widgets.active.bg_fill = theme_selection;
                    visuals.widgets.active.weak_bg_fill = theme_selection;
                    visuals.widgets.active.fg_stroke = Stroke::new(1.2_f32, theme_accent);
                    visuals.widgets.active.rounding = visuals.window_rounding;
                    visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    visuals.widgets.inactive.fg_stroke = visuals.widgets.noninteractive.fg_stroke;
                    *ui.visuals_mut() = visuals;

                    ui.horizontal_top(|ui| {
                        // ==========================================
                        // PAINEL PRINCIPAL (ESQUERDA)
                        // ==========================================
                        egui::Frame::menu(ui.style())
                            .fill(ui.visuals().window_fill())
                            .stroke(Stroke::new(1.0_f32, theme_accent))
                            .rounding(ui.visuals().window_rounding)
                            .shadow(egui::epaint::Shadow {
                                offset: Vec2::new(0.0, 4.0),
                                blur: 22.0,
                                spread: 0.0,
                                color: Color32::from_black_alpha(86),
                            })
                            .inner_margin(egui::Margin::same(6.0))
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(245.0);

                                if let Some(n_idx) = menu_idx_opt {
                                    let note_info = if n_idx < notes.len() {
                                        format!("{} '{}' [{}]", lang.tr("Nota", "Note"), notes[n_idx].lyric, notes[n_idx].pitch)
                                    } else {
                                        lang.tr("Nota Selecionada", "Selected Note").to_string()
                                    };
                                    let header = if sel_count > 1 {
                                        format!("{} ({} {})", note_info, sel_count, lang.tr("sel.", "sel."))
                                    } else {
                                        note_info
                                    };
                                    ui.label(
                                        egui::RichText::new(header)
                                            .size(11.5)
                                            .color(theme.text_primary_c32())
                                            .strong(),
                                    );
                                } else {
                                    let header = if sel_count > 0 {
                                        format!("Piano Roll ({} {})", sel_count, lang.tr(if sel_count > 1 { "selecionadas" } else { "selecionada" }, if sel_count > 1 { "selected" } else { "selected" }))
                                    } else {
                                        lang.tr("Piano Roll — Menu de Edição", "Piano Roll — Edit Menu").to_string()
                                    };
                                    ui.label(
                                        egui::RichText::new(header)
                                            .size(11.5)
                                            .color(theme.text_primary_c32())
                                            .strong(),
                                    );
                                }
                                ui.separator();

                                if let Some(note_idx) = menu_idx_opt.filter(|idx| *idx < notes.len()) {
                                    let note = &notes[note_idx];
                                    let mode_summary = note
                                        .phonemizer_override
                                        .as_deref()
                                        .and_then(crate::phonemizer::PhonemizerMode::from_name)
                                        .map(|mode| mode.info().name.to_string())
                                        .unwrap_or_else(|| lang.tr("herdado", "inherited").to_string());
                                    egui::Frame::none()
                                        .fill(theme.c32_alpha(theme.bg_panel, 210.0 / 255.0))
                                        .stroke(Stroke::new(1.0_f32, theme.card_border_c32()))
                                        .rounding(Rounding::same(5.0))
                                        .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(note.lyric.as_str())
                                                        .size(14.0)
                                                        .strong()
                                                        .color(theme.warning_c32()),
                                                );
                                                ui.label(
                                                    egui::RichText::new(note.pitch.as_str())
                                                        .size(10.0)
                                                        .color(theme.accent_c32()),
                                                );
                                                if sel_count > 1 {
                                                    ui.label(
                                                        egui::RichText::new(format!("+{}", sel_count - 1))
                                                            .size(10.0)
                                                            .color(theme.text_muted_c32()),
                                                    );
                                                }
                                            });
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{}: {}",
                                                    lang.tr("Phonemizer", "Phonemizer"),
                                                    mode_summary
                                                ))
                                                .size(9.5)
                                                .color(theme.text_primary_c32()),
                                            );
                                        });
                                    ui.add_space(5.0);
                                }

                                ui.label(
                                    egui::RichText::new(lang.tr("AÇÕES RÁPIDAS", "QUICK ACTIONS"))
                                        .size(9.0)
                                        .strong()
                                        .color(theme.success_c32()),
                                );
                                let phonemizer_quick = ui
                                    .add_sized(
                                        [ui.available_width(), 24.0],
                                        egui::Button::new(lang.tr(
                                            "ƒ  Alterar phonemizer desta nota",
                                            "ƒ  Change note phonemizer",
                                        ))
                                        .fill(theme.c32_alpha(theme.bg_panel, 185.0 / 255.0))
                                        .stroke(Stroke::new(1.0_f32, theme.accent_c32()))
                                        .rounding(Rounding::same(4.0)),
                                    )
                                    .on_hover_text(lang.tr(
                                        "Escolha um modo para uma ou mais notas selecionadas.",
                                        "Choose a mode for one or more selected notes.",
                                    ));
                                if phonemizer_quick.clicked() {
                                    state.context_menu_hovered_category = Some(ContextMenuCategory::Phonemizer);
                                    state.context_menu_category_anchor = Some(phonemizer_quick.rect);
                                    menu_click_handled = true;
                                }
                                if let Some(note_idx) = menu_idx_opt.filter(|idx| *idx < notes.len()) {
                                    let properties_quick = ui
                                        .add_sized(
                                            [ui.available_width(), 24.0],
                                            egui::Button::new(lang.tr(
                                                "▣  Propriedades detalhadas",
                                                "▣  Detailed properties",
                                            ))
                                            .fill(theme.c32_alpha(theme.bg_panel, 160.0 / 255.0))
                                            .stroke(Stroke::new(1.0_f32, theme.card_border_c32()))
                                            .rounding(Rounding::same(4.0)),
                                        )
                                        .on_hover_text(lang.tr(
                                            "Editar expressão, pitch, envelope e fonemas.",
                                            "Edit expression, pitch, envelope and phonemes.",
                                        ));
                                    if properties_quick.clicked() {
                                        state.properties_window_for_note = Some(note_idx);
                                        close_menu = true;
                                    }
                                }
                                ui.add_space(4.0);
                                ui.separator();
                                ui.label(
                                    egui::RichText::new(lang.tr("FERRAMENTAS", "TOOLS"))
                                        .size(9.0)
                                        .strong()
                                        .color(theme.info_c32()),
                                );

                                // 1. Edição Básica
                                let r_undo = ui.button(lang.tr("Desfazer  (Ctrl+Z)", "Undo  (Ctrl+Z)"));
                                if r_undo.hovered() { state.context_menu_hovered_category = None; }
                                if r_undo.clicked() {
                                    state.push_command(EditorCommand::Undo);
                                    close_menu = true;
                                }

                                let r_redo = ui.button(lang.tr("Refazer  (Ctrl+Y)", "Redo  (Ctrl+Y)"));
                                if r_redo.hovered() { state.context_menu_hovered_category = None; }
                                if r_redo.clicked() {
                                    state.push_command(EditorCommand::Redo);
                                    close_menu = true;
                                }

                                ui.separator();

                                let r_cut = ui.button(lang.tr("Recortar  (Ctrl+X)", "Cut  (Ctrl+X)"));
                                if r_cut.hovered() { state.context_menu_hovered_category = None; }
                                if r_cut.clicked() {
                                    state.push_command(EditorCommand::Cut);
                                    close_menu = true;
                                }

                                let r_copy = ui.button(lang.tr("Copiar  (Ctrl+C)", "Copy  (Ctrl+C)"));
                                if r_copy.hovered() { state.context_menu_hovered_category = None; }
                                if r_copy.clicked() {
                                    state.push_command(EditorCommand::Copy);
                                    close_menu = true;
                                }

                                let r_paste = ui.button(lang.tr("Colar  (Ctrl+V)", "Paste  (Ctrl+V)"));
                                if r_paste.hovered() { state.context_menu_hovered_category = None; }
                                if r_paste.clicked() {
                                    state.push_command(EditorCommand::Paste);
                                    close_menu = true;
                                }

                                let r_dup = ui.button(lang.tr("Duplicar Nota(s)  (Ctrl+D)", "Duplicate Note(s)  (Ctrl+D)"));
                                if r_dup.hovered() { state.context_menu_hovered_category = None; }
                                if r_dup.clicked() {
                                    on_before_change();
                                    let mut new_notes = Vec::new();
                                    let targets: Vec<usize> = if !state.selected_note_indices.is_empty() {
                                        state.selected_note_indices.iter().copied().collect()
                                    } else if let Some(idx) = menu_idx_opt {
                                        vec![idx]
                                    } else {
                                        Vec::new()
                                    };
                                    for idx in targets {
                                        if idx < notes.len() {
                                            let mut dup = notes[idx].clone();
                                            dup.position_ms += dup.duration_ms;
                                            new_notes.push(dup);
                                        }
                                    }
                                    let start_new_idx = notes.len();
                                    notes.extend(new_notes);
                                    state.selected_note_indices.clear();
                                    for i in start_new_idx..notes.len() {
                                        state.selected_note_indices.insert(i);
                                    }
                                    if start_new_idx < notes.len() {
                                        state.selected_note_index = Some(start_new_idx);
                                    }
                                    trigger_note_changed = true;
                                    close_menu = true;
                                }

                                let r_del = ui.button(lang.tr("Excluir  (Delete)", "Delete  (Delete)"));
                                if r_del.hovered() { state.context_menu_hovered_category = None; }
                                if r_del.clicked() {
                                    on_before_change();
                                    let mut to_delete: HashSet<usize> = state.selected_note_indices.clone();
                                    if to_delete.is_empty() {
                                        if let Some(idx) = menu_idx_opt {
                                            to_delete.insert(idx);
                                        }
                                    }
                                    let mut indices: Vec<usize> = to_delete.into_iter().collect();
                                    indices.sort_unstable_by(|a, b| b.cmp(a));
                                    for idx in indices {
                                        if idx < notes.len() {
                                            notes.remove(idx);
                                        }
                                    }
                                    state.selected_note_indices.clear();
                                    state.selected_note_index = None;
                                    trigger_note_changed = true;
                                    close_menu = true;
                                }

                                ui.separator();

                                let r_reset_params = ui.button(
                                    egui::RichText::new(lang.tr("Limpar Todos os Parâmetros (Reset Geral)", "Reset All Parameters (Global Reset)"))
                                        .color(theme.warning_c32())
                                        .strong(),
                                );
                                if r_reset_params.hovered() { state.context_menu_hovered_category = None; }
                                if r_reset_params.clicked() {
                                    on_before_change();
                                    let target_indices: Vec<usize> = if !state.selected_note_indices.is_empty() {
                                        state.selected_note_indices.iter().copied().collect()
                                    } else if let Some(idx) = menu_idx_opt {
                                        vec![idx]
                                    } else {
                                        (0..notes.len()).collect()
                                    };
                                    for idx in target_indices {
                                        if idx < notes.len() {
                                            notes[idx].reset_all_parameters();
                                        }
                                    }
                                    state.phoneme_cache_hash = 0;
                                    trigger_note_changed = true;
                                    close_menu = true;
                                }

                                ui.separator();

                                let r_export_demo = ui.button(
                                    egui::RichText::new(lang.tr("Exportar Seleção em Áudio (Demo / WIP)...", "Export Selection Audio (Demo / WIP)..."))
                                        .color(theme.success_c32())
                                        .strong(),
                                );
                                if r_export_demo.hovered() { state.context_menu_hovered_category = None; }
                                if r_export_demo.clicked() {
                                    state.push_command(EditorCommand::ExportSelectionAudio);
                                    close_menu = true;
                                }

                                if sel_count > 0 {
                                    let clear_cache = ui.button(egui::RichText::new(lang.tr(
                                        "Limpar cache e renderizar novamente",
                                        "Clear cache and render again",
                                    )).color(theme.warning_c32()));
                                    if clear_cache.clicked() {
                                        state.push_command(EditorCommand::ClearSelectedRenderCache);
                                        close_menu = true;
                                    }
                                }

                                ui.separator();

                                // Categorias com abertura automática ao passar o mouse (Hover)
                                let mut draw_category_item = |label: &str, cat: ContextMenuCategory| {
                                    let is_active = state.context_menu_hovered_category == Some(cat);
                                    let text_color = if is_active {
                                        theme.success_c32()
                                    } else {
                                        theme.text_primary_c32()
                                    };
                                    let text = egui::RichText::new(format!("{} ▶", label))
                                        .size(11.0)
                                        .color(text_color);
                                    let btn = egui::Button::new(if is_active { text.strong() } else { text })
                                        .fill(if is_active {
                                            theme.bg_header_c32()
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .stroke(if is_active {
                                            Stroke::new(1.0_f32, theme.accent_c32())
                                        } else {
                                            Stroke::NONE
                                        })
                                        .rounding(Rounding::same(4.0));
                                    let r = ui.add_sized([ui.available_width(), 22.0], btn);
                                    if r.hovered() {
                                        state.context_menu_hovered_category = Some(cat);
                                        state.context_menu_category_anchor = Some(r.rect);
                                    }
                                    if r.clicked() {
                                        state.context_menu_hovered_category = Some(cat);
                                        state.context_menu_category_anchor = Some(r.rect);
                                        menu_click_handled = true;
                                    }
                                };

                                draw_category_item(lang.tr("Seleção", "Selection"), ContextMenuCategory::Selection);
                                draw_category_item(lang.tr("Quantização & Grade", "Quantization & Grid"), ContextMenuCategory::QuantizeGrade);
                                draw_category_item(lang.tr("Letras & Fonemas", "Lyrics & Phonemes"), ContextMenuCategory::LyricsPhonemes);
                                draw_category_item(lang.tr("Phonemizer por nota", "Per-note phonemizer"), ContextMenuCategory::Phonemizer);
                                draw_category_item(lang.tr("Transformações Musicais", "Musical Transforms"), ContextMenuCategory::MusicalTransform);
                                draw_category_item(lang.tr("Expressão & Articulação", "Expression & Articulation"), ContextMenuCategory::Expression);
                                draw_category_item(lang.tr("Transposição", "Transpose"), ContextMenuCategory::Transpose);
                                draw_category_item(lang.tr("Pre-tunning & Afinação", "Pre-tunning & Tuning"), ContextMenuCategory::AutoPitch);
                                draw_category_item(lang.tr("Presets de Vibrato Vocal", "Vocal Vibrato Presets"), ContextMenuCategory::Vibrato);

                                if let Some(n_idx) = menu_idx_opt {
                                    ui.separator();
                                    let r_prop = ui.button(
                                        egui::RichText::new(lang.tr("Propriedades Detalhadas da Nota...", "Detailed Note Properties..."))
                                            .color(theme.text_primary_c32()),
                                    );
                                    if r_prop.hovered() { state.context_menu_hovered_category = None; }
                                    if r_prop.clicked() {
                                        state.properties_window_for_note = Some(n_idx);
                                        close_menu = true;
                                    }
                                }
                            });
                        });

                    // ==========================================
                    // SUB-PAINEL FLYOUT AO PASSAR O MOUSE (DIREITA)
                    // ==========================================
                    if let Some(cat) = state.context_menu_hovered_category {
                        if let Some(anchor) = state.context_menu_category_anchor {
                            let rect = flyout_rect(anchor, screen_rect, cat);
                            state.context_menu_flyout_rect = Some(rect);
                            egui::Area::new(egui::Id::new(("piano_roll_note_context_flyout", cat)))
                                .fixed_pos(rect.min)
                                .order(egui::Order::Tooltip)
                                .show(ui.ctx(), |ui| {

                            egui::Frame::menu(ui.style())
                                .fill(ui.visuals().window_fill())
                                .stroke(Stroke::new(1.0_f32, theme_accent))
                                .rounding(ui.visuals().window_rounding)
                                .shadow(egui::epaint::Shadow {
                                    offset: Vec2::new(0.0, 4.0),
                                    blur: 22.0,
                                    spread: 0.0,
                                    color: Color32::from_black_alpha(86),
                                })
                                .inner_margin(egui::Margin::same(6.0))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(260.0);

                                    match cat {
                                        ContextMenuCategory::Selection => {
                                            ui.label(egui::RichText::new(lang.tr("Seleção", "Selection")).size(11.0).color(theme.accent_c32()).strong());
                                            ui.separator();
                                            if ui.button(lang.tr("Selecionar Tudo (Ctrl+A)", "Select All (Ctrl+A)")).clicked() {
                                                state.selected_note_indices = (0..notes.len()).collect();
                                                if !notes.is_empty() {
                                                    state.selected_note_index = Some(0);
                                                }
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Desmarcar Seleção (Ctrl+Shift+A)", "Deselect (Ctrl+Shift+A)")).clicked() {
                                                state.selected_note_indices.clear();
                                                state.selected_note_index = None;
                                                close_menu = true;
                                            }
                                            ui.separator();
                                            if ui.button(
                                                egui::RichText::new(lang.tr("Exportar Seleção em Áudio (Demo / WIP)...", "Export Selected Audio (Demo / WIP)..."))
                                                    .color(theme.success_c32())
                                                    .strong(),
                                            ).clicked() {
                                                state.push_command(EditorCommand::ExportSelectionAudio);
                                                close_menu = true;
                                            }
                                            ui.separator();
                                            ui.label(egui::RichText::new(lang.tr("Seleção Inteligente", "Smart Selection")).size(10.0).color(theme.text_muted_c32()));
                                            if ui.button(lang.tr("Selecionar Notas Curtas (< 120ms)", "Select Short Notes (< 120ms)")).clicked() {
                                                state.selected_note_indices.clear();
                                                for (i, n) in notes.iter().enumerate() {
                                                    if n.duration_ms < 120.0 {
                                                        state.selected_note_indices.insert(i);
                                                    }
                                                }
                                                state.selected_note_index = state.selected_note_indices.iter().next().copied();
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Selecionar Notas Muito Curtas (< 60ms)", "Select Very Short Notes (< 60ms)")).clicked() {
                                                state.selected_note_indices.clear();
                                                for (i, n) in notes.iter().enumerate() {
                                                    if n.duration_ms < 60.0 {
                                                        state.selected_note_indices.insert(i);
                                                    }
                                                }
                                                state.selected_note_index = state.selected_note_indices.iter().next().copied();
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Selecionar Notas Alternadas (Pares)", "Select Alternating Notes (Even)")).clicked() {
                                                state.selected_note_indices = (0..notes.len())
                                                    .filter(|i| i % 2 == 0)
                                                    .collect();
                                                state.selected_note_index = state.selected_note_indices.iter().next().copied();
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Selecionar Notas Alternadas (Ímpares)", "Select Alternating Notes (Odd)")).clicked() {
                                                state.selected_note_indices = (0..notes.len())
                                                    .filter(|i| i % 2 == 1)
                                                    .collect();
                                                state.selected_note_index = state.selected_note_indices.iter().next().copied();
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Selecionar Mesma Altura da Nota", "Select Same Pitch as Note")).clicked() {
                                                if let Some(reference_idx) = menu_idx_opt {
                                                    if let Some(reference) = notes.get(reference_idx) {
                                                        let midi = reference.midi_key();
                                                        state.selected_note_indices = notes
                                                            .iter()
                                                            .enumerate()
                                                            .filter(|(_, note)| note.midi_key() == midi)
                                                            .map(|(idx, _)| idx)
                                                            .collect();
                                                        state.selected_note_index = state.selected_note_indices.iter().next().copied();
                                                    }
                                                }
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Selecionar Mesmo Lyric da Nota", "Select Same Lyric as Note")).clicked() {
                                                if let Some(reference_idx) = menu_idx_opt {
                                                    if let Some(reference) = notes.get(reference_idx) {
                                                        let lyric = reference.lyric.clone();
                                                        state.selected_note_indices = notes
                                                            .iter()
                                                            .enumerate()
                                                            .filter(|(_, note)| note.lyric == lyric)
                                                            .map(|(idx, _)| idx)
                                                            .collect();
                                                        state.selected_note_index = state.selected_note_indices.iter().next().copied();
                                                    }
                                                }
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Selecionar Notas Sobrepostas", "Select Overlapping Notes")).clicked() {
                                                state.push_command(EditorCommand::SelectOverlapping);
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Selecionar Fora da Escala Ativa", "Select Out of Active Scale")).clicked() {
                                                state.push_command(EditorCommand::SelectOutOfScale);
                                                close_menu = true;
                                            }
                                        }

                                        ContextMenuCategory::QuantizeGrade => {
                                            ui.label(egui::RichText::new(lang.tr("Quantização & Grade", "Quantization & Grid")).size(11.0).color(theme.accent_c32()).strong());
                                            ui.separator();
                                            if ui.button(lang.tr("Alinhar / Quantizar Snap Atual", "Align / Quantize to Current Snap")).clicked() {
                                                state.push_command(EditorCommand::QuantizeSnap);
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Quantizar Durações", "Quantize Durations")).clicked() {
                                                state.push_command(EditorCommand::QuantizeDurations);
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Corrigir Sobreposição (Trim Overlaps)", "Fix Overlaps (Trim Overlaps)")).clicked() {
                                                state.push_command(EditorCommand::FixOverlaps);
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Conectar Finais das Notas (Legato)", "Connect Note Ends (Legato)")).clicked() {
                                                state.push_command(EditorCommand::Legato);
                                                close_menu = true;
                                            }
                                        }

                                        ContextMenuCategory::LyricsPhonemes => {
                                            ui.label(egui::RichText::new(lang.tr("Letras & Fonemas", "Lyrics & Phonemes")).size(11.0).color(theme.accent_c32()).strong());
                                            ui.separator();
                                            if ui.button(lang.tr("Inserir Letras em Lote... (Ctrl+Shift+L)", "Insert Batch Lyrics... (Ctrl+Shift+L)")).clicked() {
                                                state.push_command(EditorCommand::OpenBatchLyrics);
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Limpar Sufixos de Afinação (_A3, _C4...)", "Clean Pitch Suffixes (_A3, _C4...)")).clicked() {
                                                state.push_command(EditorCommand::CleanPitchSuffixes);
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Forçar Atualização de Fonemas", "Force Phoneme Update")).clicked() {
                                                let target_indices: Vec<usize> =
                                                    if !state.selected_note_indices.is_empty() {
                                                        state.selected_note_indices.iter().copied().collect()
                                                    } else {
                                                        menu_idx_opt.into_iter().collect()
                                                    };
                                                if target_indices.is_empty() {
                                                    state.push_command(EditorCommand::RephonemizeAll);
                                                } else {
                                                    state.push_command(
                                                        EditorCommand::RephonemizeNotes(target_indices),
                                                    );
                                                }
                                                close_menu = true;
                                            }
                                            ui.separator();
                                            ui.label(
                                                egui::RichText::new(lang.tr("Conversão japonesa das notas", "Japanese note conversion"))
                                                    .size(10.0)
                                                    .color(theme.text_muted_c32()),
                                            );
                                            let target_indices: Vec<usize> = if !state.selected_note_indices.is_empty() {
                                                state.selected_note_indices.iter().copied().collect()
                                            } else if let Some(idx) = menu_idx_opt {
                                                vec![idx]
                                            } else {
                                                Vec::new()
                                            };

                                            if ui.button(lang.tr("Converter VCV → CV", "Convert VCV → CV")).clicked() {
                                                let replacements: Vec<(usize, String)> = target_indices
                                                    .iter()
                                                    .filter_map(|&idx| {
                                                        notes.get(idx).map(|note| {
                                                            (
                                                                idx,
                                                                crate::phonemizer::japanese::vcv_to_cv_lyric(&note.lyric),
                                                            )
                                                        })
                                                    })
                                                    .filter(|(idx, lyric)| notes[*idx].lyric != *lyric)
                                                    .collect();
                                                if !replacements.is_empty() {
                                                    on_before_change();
                                                    for (idx, lyric) in replacements {
                                                        notes[idx].lyric = lyric;
                                                    }
                                                    state.phoneme_cache_hash = 0;
                                                    trigger_note_changed = true;
                                                }
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Converter CV → VCV", "Convert CV → VCV")).clicked() {
                                                let original_lyrics: Vec<String> = notes.iter().map(|note| note.lyric.clone()).collect();
                                                let replacements: Vec<(usize, String)> = target_indices
                                                    .iter()
                                                    .filter_map(|&idx| {
                                                        original_lyrics.get(idx).map(|lyric| {
                                                            let previous = idx.checked_sub(1).and_then(|prev| original_lyrics.get(prev));
                                                            (
                                                                idx,
                                                                crate::phonemizer::japanese::cv_to_vcv_lyric(
                                                                    lyric,
                                                                    previous.map(String::as_str),
                                                                ),
                                                            )
                                                        })
                                                    })
                                                    .filter(|(idx, lyric)| notes[*idx].lyric != *lyric)
                                                    .collect();
                                                if !replacements.is_empty() {
                                                    on_before_change();
                                                    for (idx, lyric) in replacements {
                                                        notes[idx].lyric = lyric;
                                                    }
                                                    state.phoneme_cache_hash = 0;
                                                    trigger_note_changed = true;
                                                }
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Remover caracteres não-Hiragana", "Remove non-Hiragana characters")).clicked() {
                                                let replacements: Vec<(usize, String)> = target_indices
                                                    .iter()
                                                    .filter_map(|&idx| {
                                                        notes.get(idx).map(|note| {
                                                            (
                                                                idx,
                                                                crate::phonemizer::japanese::remove_non_hiragana(&note.lyric),
                                                            )
                                                        })
                                                    })
                                                    .filter(|(idx, lyric)| notes[*idx].lyric != *lyric)
                                                    .collect();
                                                if !replacements.is_empty() {
                                                    on_before_change();
                                                    for (idx, lyric) in replacements {
                                                        notes[idx].lyric = lyric;
                                                    }
                                                    state.phoneme_cache_hash = 0;
                                                    trigger_note_changed = true;
                                                }
                                                close_menu = true;
                                            }
                                            ui.separator();
                                            if ui.button(
                                                egui::RichText::new(lang.tr("Resetar Tempos dos Fonemas", "Reset Phoneme Timings"))
                                                    .color(theme.warning_c32()),
                                            ).clicked() {
                                                on_before_change();
                                                let target_indices: Vec<usize> = if !state.selected_note_indices.is_empty() {
                                                    state.selected_note_indices.iter().copied().collect()
                                                } else if let Some(idx) = menu_idx_opt {
                                                    vec![idx]
                                                } else {
                                                    (0..notes.len()).collect()
                                                };
                                                for idx in target_indices {
                                                    if idx < notes.len() {
                                                        notes[idx].phoneme_durations_ms.clear();
                                                        notes[idx].expressions.consonant_timing_offset_ms = 0.0;
                                                        notes[idx].expressions.preutter_offset_ms = 0.0;
                                                        notes[idx].expressions.overlap_offset_ms = 0.0;
                                                    }
                                                }
                                                state.phoneme_cache_hash = 0;
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui.button(
                                                egui::RichText::new(lang.tr("Limpar Todos os Parâmetros da Nota", "Reset All Note Parameters"))
                                                    .color(theme.warning_c32()),
                                            ).clicked() {
                                                on_before_change();
                                                let target_indices: Vec<usize> = if !state.selected_note_indices.is_empty() {
                                                    state.selected_note_indices.iter().copied().collect()
                                                } else if let Some(idx) = menu_idx_opt {
                                                    vec![idx]
                                                } else {
                                                    (0..notes.len()).collect()
                                                };
                                                for idx in target_indices {
                                                    if idx < notes.len() {
                                                        notes[idx].reset_all_parameters();
                                                    }
                                                }
                                                state.phoneme_cache_hash = 0;
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                        }

                                        ContextMenuCategory::Phonemizer => {
                                            ui.label(
                                                egui::RichText::new(lang.tr(
                                                    "Phonemizer por nota",
                                                    "Per-note phonemizer",
                                                ))
                                                .size(11.0)
                                                .color(theme.accent_c32())
                                                .strong(),
                                            );
                                            ui.label(
                                                egui::RichText::new(lang.tr(
                                                    "A nota pode sobrescrever o modo da faixa.",
                                                    "A note can override the track mode.",
                                                ))
                                                .size(10.0)
                                                .color(theme.text_muted_c32()),
                                            );
                                            ui.separator();

                                            let target_indices =
                                                phonemizer_targets(state, menu_idx_opt, notes.len());
                                            let inherited_count = target_indices
                                                .iter()
                                                .filter(|&&idx| notes[idx].phonemizer_override.is_none())
                                                .count();
                                            let selected_label = if target_indices.len() > 1 {
                                                format!(
                                                    "{} {}",
                                                    target_indices.len(),
                                                    lang.tr("notas selecionadas", "selected notes"),
                                                )
                                            } else {
                                                lang.tr("1 nota selecionada", "1 selected note").to_string()
                                            };
                                            ui.label(
                                                egui::RichText::new(selected_label)
                                                    .size(10.0)
                                                    .color(theme.text_primary_c32()),
                                            );

                                            let mut set_override =
                                                |value: Option<String>, close: &mut bool| {
                                                    let changed = target_indices.iter().any(|&idx| {
                                                        notes[idx].phonemizer_override != value
                                                    });
                                                    if changed {
                                                        on_before_change();
                                                        for &idx in &target_indices {
                                                            notes[idx].phonemizer_override = value.clone();
                                                        }
                                                        state.phoneme_cache_hash = 0;
                                                        trigger_note_changed = true;
                                                    }
                                                    *close = true;
                                                };

                                            let inherited = ui
                                                .button(lang.tr(
                                                    "Herdar da faixa / projeto",
                                                    "Inherit from track / project",
                                                ))
                                                .on_hover_text(lang.tr(
                                                    "Remove o override desta nota.",
                                                    "Remove this note's override.",
                                                ));
                                            if inherited.clicked() {
                                                set_override(None, &mut close_menu);
                                            }

                                            let manual = ui.button(lang.tr(
                                                "Manual / Sem phonemizer",
                                                "Manual / No phonemizer",
                                            ));
                                            if manual.clicked() {
                                                set_override(
                                                    Some(format!(
                                                        "{:?}",
                                                        crate::phonemizer::PhonemizerMode::None
                                                    )),
                                                    &mut close_menu,
                                                );
                                            }

                                            if inherited_count == target_indices.len()
                                                && !target_indices.is_empty()
                                            {
                                                ui.label(
                                                    egui::RichText::new(lang.tr(
                                                        "Atualmente herdando o modo da faixa.",
                                                        "Currently inheriting the track mode.",
                                                    ))
                                                    .size(9.5)
                                                    .italics()
                                                    .color(theme.text_muted_c32()),
                                                );
                                            }

                                            ui.separator();
                                            egui::ScrollArea::vertical()
                                                .max_height(300.0)
                                                .show(ui, |ui| {
                                                    for mode in crate::phonemizer::PhonemizerMode::ALL {
                                                        let mode_name = format!("{:?}", mode);
                                                        let label = phonemizer_mode_label(mode);
                                                        let source = mode.info().source;
                                                        let button = ui.button(label).on_hover_text(source);
                                                        if button.clicked() {
                                                            set_override(
                                                                Some(mode_name),
                                                                &mut close_menu,
                                                            );
                                                        }
                                                    }
                                                });
                                        }

                                        ContextMenuCategory::MusicalTransform => {
                                            ui.label(egui::RichText::new(lang.tr("Transformações Musicais", "Musical Transforms")).size(11.0).color(theme.accent_c32()).strong());
                                            ui.separator();
                                            if ui.button(lang.tr("Humanizar Posições e Velocities", "Humanize Positions and Velocities")).clicked() {
                                                state.push_command(EditorCommand::Humanize);
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Inverter Melodia (Retrógrado)", "Invert Melody (Retrograde)")).clicked() {
                                                state.push_command(EditorCommand::InvertRetrograde);
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Espelhar Intervalos (Inversão)", "Mirror Intervals (Inversion)")).clicked() {
                                                state.push_command(EditorCommand::InvertIntervals);
                                                close_menu = true;
                                            }
                                        }

                                        ContextMenuCategory::Expression => {
                                            ui.label(egui::RichText::new(lang.tr("Expressão & Articulação", "Expression & Articulation")).size(11.0).color(theme.accent_c32()).strong());
                                            ui.separator();
                                            let target_indices: Vec<usize> = if !state.selected_note_indices.is_empty() {
                                                state.selected_note_indices.iter().copied().collect()
                                            } else if let Some(idx) = menu_idx_opt {
                                                vec![idx]
                                            } else {
                                                Vec::new()
                                            };
                                            if ui.button(lang.tr("Aplicar padrões de novas notas", "Apply new-note defaults")).clicked() {
                                                on_before_change();
                                                for idx in target_indices.iter().copied() {
                                                    if let Some(note) = notes.get_mut(idx) {
                                                        note.expressions.dynamics = state.default_note_dynamics;
                                                        note.expressions.volume = state.default_note_volume;
                                                        note.expressions.attack = state.default_note_attack;
                                                        note.expressions.decay = state.default_note_decay;
                                                    }
                                                }
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Normalizar expressão (0 / 100)", "Normalize expression (0 / 100)")).clicked() {
                                                on_before_change();
                                                for idx in target_indices.iter().copied() {
                                                    if let Some(note) = notes.get_mut(idx) {
                                                        note.expressions.dynamics = 0.0;
                                                        note.expressions.volume = 100.0;
                                                        note.expressions.attack = 100.0;
                                                        note.expressions.decay = 0.0;
                                                    }
                                                }
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                        }

                                        ContextMenuCategory::Transpose => {
                                            ui.label(egui::RichText::new(lang.tr("Transposição", "Transpose")).size(11.0).color(theme.accent_c32()).strong());
                                            ui.separator();
                                            let mut apply_transpose = |semitones: i32| {
                                                on_before_change();
                                                let target_indices: Vec<usize> = if !state.selected_note_indices.is_empty() {
                                                    state.selected_note_indices.iter().copied().collect()
                                                } else if let Some(idx) = menu_idx_opt {
                                                    vec![idx]
                                                } else {
                                                    (0..notes.len()).collect()
                                                };
                                                for idx in target_indices {
                                                    if idx < notes.len() {
                                                        let cur_midi = notes[idx].midi_key() as i32;
                                                        let new_midi = (cur_midi + semitones).clamp(state.min_midi as i32, state.max_midi as i32) as u8;
                                                        notes[idx].pitch = midi_to_note_name(new_midi);
                                                    }
                                                }
                                                trigger_note_changed = true;
                                                close_menu = true;
                                             };

                                            if ui.button(lang.tr("Transpor +1 Semitom (Seta Cima)", "Transpose +1 Semitone (Up Arrow)")).clicked() {
                                                apply_transpose(1);
                                            }
                                            if ui.button(lang.tr("Transpor -1 Semitom (Seta Baixo)", "Transpose -1 Semitone (Down Arrow)")).clicked() {
                                                apply_transpose(-1);
                                            }
                                            if ui.button(lang.tr("Transpor +1 Oitava (+12)", "Transpose +1 Octave (+12)")).clicked() {
                                                apply_transpose(12);
                                            }
                                            if ui.button(lang.tr("Transpor -1 Oitava (-12)", "Transpose -1 Octave (-12)")).clicked() {
                                                apply_transpose(-12);
                                            }
                                        }

                                        ContextMenuCategory::AutoPitch => {
                                            ui.label(egui::RichText::new(lang.tr("Pre-tunning & Afinação", "Pre-tunning & Tuning")).size(11.0).color(theme.accent_c32()).strong());
                                            ui.separator();
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Pre-tunning Suave / Pop", "Smooth / Pop Pre-tunning"))
                                                        .color(theme.accent_c32())
                                                        .strong(),
                                                )
                                                .clicked()
                                            {
                                                apply_autopitch_to_selection(notes, &state.selected_note_indices, AutoPitchStyle::SmoothPop);
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Pre-tunning Natural (Humano)", "Natural Pre-tunning (Human)"))
                                                        .color(theme.note_selected_fill_c32()),
                                                )
                                                .clicked()
                                            {
                                                apply_autopitch_to_selection(notes, &state.selected_note_indices, AutoPitchStyle::Natural);
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Pre-tunning Balada / Emotivo", "Ballad / Expressive Pre-tunning"))
                                                        .color(theme.accent_c32()),
                                                )
                                                .clicked()
                                            {
                                                apply_autopitch_to_selection(notes, &state.selected_note_indices, AutoPitchStyle::Expressive);
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Pre-tunning Rock / Belting", "Rock / Belting Pre-tunning"))
                                                        .color(theme.warning_c32()),
                                                )
                                                .clicked()
                                            {
                                                apply_autopitch_to_selection(notes, &state.selected_note_indices, AutoPitchStyle::RockPower);
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Pre-tunning R&B / Soul", "R&B / Soul Pre-tunning"))
                                                        .color(theme.pitch_curve_c32()),
                                                )
                                                .clicked()
                                            {
                                                apply_autopitch_to_selection(notes, &state.selected_note_indices, AutoPitchStyle::RnBSoul);
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Pre-tunning Hard Tune / Snap", "Hard Tune / Snap Pre-tunning"))
                                                        .color(theme.success_c32()),
                                                )
                                                .clicked()
                                            {
                                                apply_autopitch_to_selection(notes, &state.selected_note_indices, AutoPitchStyle::HardTune);
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Pre-tunning Folk / Acústico", "Folk / Acoustic Pre-tunning"))
                                                        .color(theme.text_primary_c32()),
                                                )
                                                .clicked()
                                            {
                                                apply_autopitch_to_selection(notes, &state.selected_note_indices, AutoPitchStyle::AcousticFolk);
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Pre-tunning Lírico / Ópera", "Lyrical / Opera Pre-tunning"))
                                                        .color(theme.info_c32()),
                                                )
                                                .clicked()
                                            {
                                                apply_autopitch_to_selection(notes, &state.selected_note_indices, AutoPitchStyle::LyricalOpera);
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }

                                            ui.separator();
                                            if ui.button(lang.tr("Pre-tunning... (Ctrl+Alt+P)", "Pre-tunning... (Ctrl+Alt+P)")).clicked() {
                                                state.push_command(EditorCommand::OpenAutoPitchWindow);
                                                close_menu = true;
                                            }
                                            if ui.button(lang.tr("Aplicar Pre-tunning Suave em Tudo", "Apply Soft Pre-tunning to All")).clicked() {
                                                state.push_command(EditorCommand::AutoPitchAll);
                                                close_menu = true;
                                            }

                                            ui.separator();
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Limpar Curvas de Pitch e Vibrato", "Clear Pitch Curves and Vibrato"))
                                                        .color(theme.text_muted_c32()),
                                                )
                                                .clicked()
                                            {
                                                for &idx in &state.selected_note_indices {
                                                    if idx < notes.len() {
                                                        notes[idx].pitch_bend.points.clear();
                                                        notes[idx].vibrato.length_pct = 0.0;
                                                    }
                                                }
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new(lang.tr("Resetar Envelopes de Volume", "Reset Volume Envelopes"))
                                                        .color(theme.text_muted_c32()),
                                                )
                                                .clicked()
                                            {
                                                for &idx in &state.selected_note_indices {
                                                    if idx < notes.len() {
                                                        notes[idx].envelope = crate::dsp::envelope::UtauEnvelope::default();
                                                    }
                                                }
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            }
                                        }

                                        ContextMenuCategory::Vibrato => {
                                            ui.label(egui::RichText::new(lang.tr("Presets de Vibrato Vocal", "Vocal Vibrato Presets")).size(11.0).color(theme.accent_c32()).strong());
                                            ui.separator();
                                            let mut apply_vibrato = |len: f64, depth: f64, period: f64, f_in: f64, f_out: f64| {
                                                let targets: Vec<usize> = if !state.selected_note_indices.is_empty() {
                                                    state.selected_note_indices.iter().copied().collect()
                                                } else if let Some(idx) = menu_idx_opt {
                                                    vec![idx]
                                                } else {
                                                    (0..notes.len()).collect()
                                                };
                                                for idx in targets {
                                                    if idx < notes.len() {
                                                        notes[idx].vibrato.length_pct = len;
                                                        notes[idx].vibrato.depth_cents = depth;
                                                        notes[idx].vibrato.period_ms = period;
                                                        notes[idx].vibrato.fade_in_pct = f_in;
                                                        notes[idx].vibrato.fade_out_pct = f_out;
                                                    }
                                                }
                                                trigger_note_changed = true;
                                                close_menu = true;
                                            };

                                            if ui.button(lang.tr("Pop Suave (65% / 48c / 5.7 Hz)", "Soft Pop (65% / 48c / 5.7 Hz)")).clicked() {
                                                apply_vibrato(65.0, 48.0, 175.0, 25.0, 15.0);
                                            }
                                            if ui.button(lang.tr("Dramático (75% / 75c / 6.2 Hz)", "Dramatic (75% / 75c / 6.2 Hz)")).clicked() {
                                                apply_vibrato(75.0, 75.0, 160.0, 20.0, 10.0);
                                            }
                                            if ui.button(lang.tr("Balada (80% / 50c / 4.5 Hz)", "Ballad (80% / 50c / 4.5 Hz)")).clicked() {
                                                apply_vibrato(80.0, 50.0, 220.0, 35.0, 15.0);
                                            }
                                            if ui.button(lang.tr("Rápido (60% / 60c / 7.0 Hz)", "Fast (60% / 60c / 7.0 Hz)")).clicked() {
                                                apply_vibrato(60.0, 60.0, 140.0, 20.0, 10.0);
                                            }
                                            if ui.button(lang.tr("Desligar Vibrato", "Turn Off Vibrato")).clicked() {
                                                apply_vibrato(0.0, 0.0, 175.0, 0.0, 0.0);
                                            }
                                        }
                                    }
                                });
                            });
                                });
                        }
                    }
                });
            });
        });

        if !menu_click_handled
            && ui.input(|i| i.pointer.primary_clicked() || i.pointer.secondary_clicked())
        {
            if let Some(mpos) = ui.input(|i| i.pointer.interact_pos()) {
                let menu_rect = Rect::from_min_size(
                    safe_menu_pos - Vec2::new(10.0, 10.0),
                    Vec2::new(NOTE_CONTEXT_MAIN_WIDTH + 20.0, 650.0),
                );
                let flyout_rect = state.context_menu_flyout_rect.map(|rect| rect.expand(10.0));
                let in_menu = menu_rect.contains(mpos);
                let in_flyout = flyout_rect.is_some_and(|rect| rect.contains(mpos));
                if !in_menu && !in_flyout {
                    close_menu = true;
                }
            }
        }

        if close_menu {
            state.context_menu_note_idx = None;
            state.context_menu_pos = None;
            state.context_menu_hovered_category = None;
            state.context_menu_category_anchor = None;
            state.context_menu_flyout_rect = None;
        }

        if trigger_note_changed {
            state.continuous_edit_dirty = true;
            on_note_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))
    }

    #[test]
    fn flyout_opens_to_the_right_when_there_is_room() {
        let rect = flyout_rect(
            Rect::from_min_size(Pos2::new(120.0, 180.0), Vec2::new(250.0, 22.0)),
            screen(),
            ContextMenuCategory::Selection,
        );
        assert_eq!(rect.left(), 376.0);
        assert_eq!(rect.top(), 180.0);
    }

    #[test]
    fn flyout_switches_to_the_left_near_the_right_edge() {
        let rect = flyout_rect(
            Rect::from_min_size(Pos2::new(1050.0, 180.0), Vec2::new(120.0, 22.0)),
            screen(),
            ContextMenuCategory::Selection,
        );
        assert_eq!(rect.right(), 1044.0);
    }

    #[test]
    fn flyout_is_clamped_to_top_and_bottom() {
        let top = flyout_rect(
            Rect::from_min_size(Pos2::new(120.0, -100.0), Vec2::new(250.0, 22.0)),
            screen(),
            ContextMenuCategory::Selection,
        );
        let bottom = flyout_rect(
            Rect::from_min_size(Pos2::new(120.0, 780.0), Vec2::new(250.0, 22.0)),
            screen(),
            ContextMenuCategory::Selection,
        );
        assert_eq!(top.top(), 10.0);
        assert_eq!(bottom.bottom(), 790.0);
    }

    #[test]
    fn tall_phonemizer_flyout_still_fits_inside_viewport() {
        let rect = flyout_rect(
            Rect::from_min_size(Pos2::new(120.0, 400.0), Vec2::new(250.0, 22.0)),
            screen(),
            ContextMenuCategory::Phonemizer,
        );
        assert!(rect.top() >= 10.0);
        assert!(rect.bottom() <= 790.0);
    }
}
