use super::*;

pub(super) fn draw(
    ui: &mut egui::Ui,
    notes: &mut crate::project::SharedVec<UNote>,
    state: &mut PianoRollState,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    on_note_changed: &mut dyn FnMut(),
) {
    if let Some(prop_idx) = state.properties_window_for_note {
        if prop_idx < notes.len() {
            let mut close_window = false;
            let mut modal_note_changed = false;
            let note = &mut notes[prop_idx];
            let original_note = note.clone();
            let mut properties_pointer_down = false;
            let mut properties_text_focused = false;
            ui.ctx().show_viewport_immediate(
                egui::ViewportId::from_hash_of("note_properties_native_viewport"),
                egui::ViewportBuilder::default()
                    .with_title(format!(
                        "{} [{}] - Kamafeu Studio",
                        lang.tr("Propriedades da Nota", "Note Properties"),
                        note.pitch
                    ))
                    .with_inner_size([340.0, 430.0])
                    .with_min_inner_size([300.0, 350.0]),
                |ctx, _class| {
                    crate::gui::history::normalize_text_history_shortcuts(ctx);
                    if !crate::gui::history::text_edit_has_focus(ctx) {
                        if let Some(action) = crate::gui::history::history_shortcut(ctx) {
                            crate::gui::history::consume_history_shortcut(ctx);
                            match action {
                                crate::gui::history::HistoryAction::Undo => {
                                    state.push_command(EditorCommand::Undo);
                                }
                                crate::gui::history::HistoryAction::Redo => {
                                    state.push_command(EditorCommand::Redo);
                                }
                            }
                        }
                    }
                    properties_pointer_down =
                        ctx.input(|i| i.pointer.primary_down() || i.pointer.secondary_down());
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.heading(
                            egui::RichText::new(format!(
                                "{}: {} ({})",
                                lang.tr("Nota", "Note"),
                                note.lyric,
                                note.pitch
                            ))
                            .size(14.0)
                            .color(theme.text_primary_c32()),
                        );
                        ui.separator();

                        let mut prop_changed = false;
                        egui::Grid::new("prop_grid")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(lang.tr("Letra (Lyric):", "Lyric:"));
                                if ui.text_edit_singleline(&mut note.lyric).changed() {
                                    prop_changed = true;
                                }
                                ui.end_row();

                                ui.label(lang.tr("Duração (ms):", "Duration (ms):"));
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut note.duration_ms)
                                            .speed(1.0)
                                            .range(20.0..=10000.0)
                                            .suffix(" ms"),
                                    )
                                    .changed()
                                {
                                    prop_changed = true;
                                }
                                ui.end_row();

                                ui.label(lang.tr("Vel. da Consoante:", "Consonant Velocity:"));
                                if ui
                                    .add(
                                        egui::DragValue::new(
                                            &mut note.expressions.consonant_velocity,
                                        )
                                        .speed(1.0)
                                        .range(-100.0..=200.0)
                                        .suffix(" %"),
                                    )
                                    .changed()
                                {
                                    prop_changed = true;
                                }
                                ui.end_row();

                                ui.label(lang.tr("Modulação (MOD):", "Modulation (MOD):"));
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut note.expressions.modulation)
                                            .speed(1.0)
                                            .range(0.0..=200.0)
                                            .suffix(" %"),
                                    )
                                    .changed()
                                {
                                    prop_changed = true;
                                }
                                ui.end_row();
                            });

                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(
                                lang.tr("Parâmetros de Vibrato", "Vibrato Parameters"),
                            )
                            .strong()
                            .color(ui.visuals().hyperlink_color),
                        );

                        egui::Grid::new("vibrato_grid")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(lang.tr("Comprimento (%):", "Length (%):"));
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut note.vibrato.length_pct,
                                            0.0..=100.0,
                                        )
                                        .suffix(" %"),
                                    )
                                    .changed()
                                {
                                    prop_changed = true;
                                }
                                ui.end_row();

                                ui.label(lang.tr("Profundidade (cents):", "Depth (cents):"));
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut note.vibrato.depth_cents,
                                            0.0..=200.0,
                                        )
                                        .suffix(" c"),
                                    )
                                    .changed()
                                {
                                    prop_changed = true;
                                }
                                ui.end_row();

                                ui.label(lang.tr("Período (ms):", "Period (ms):"));
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut note.vibrato.period_ms,
                                            50.0..=450.0,
                                        )
                                        .suffix(" ms"),
                                    )
                                    .changed()
                                {
                                    prop_changed = true;
                                }
                                ui.end_row();

                                ui.label(lang.tr("Fade In (%):", "Fade In (%):"));
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut note.vibrato.fade_in_pct,
                                            0.0..=100.0,
                                        )
                                        .suffix(" %"),
                                    )
                                    .changed()
                                {
                                    prop_changed = true;
                                }
                                ui.end_row();

                                ui.label(lang.tr("Fade Out (%):", "Fade Out (%):"));
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut note.vibrato.fade_out_pct,
                                            0.0..=100.0,
                                        )
                                        .suffix(" %"),
                                    )
                                    .changed()
                                {
                                    prop_changed = true;
                                }
                                ui.end_row();
                            });

                        if prop_changed {
                            modal_note_changed = true;
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button("OK").clicked() {
                                close_window = true;
                            }
                        });
                    });
                    properties_text_focused = crate::gui::history::text_edit_has_focus(ctx);
                    if ctx.input(|i| i.viewport().close_requested()) {
                        close_window = true;
                    }
                },
            );

            if modal_note_changed {
                state
                    .property_edit_snapshot
                    .get_or_insert((prop_idx, original_note));
                state.continuous_edit_dirty = true;
            }
            if state.property_edit_snapshot.is_some()
                && ((!properties_pointer_down && !properties_text_focused) || close_window)
            {
                on_note_changed();
            }

            if close_window {
                state.properties_window_for_note = None;
            }
        } else {
            state.properties_window_for_note = None;
        }
    }
}
