use super::meters::draw_monitor_capsule;
use super::{draw_follow_menu, toggle_style, toolbar_divider, transition_time};
use crate::gui::piano_roll::state::{MusicalScale, PianoRollState, ROOT_NOTE_NAMES};
use crate::gui::theme::ThemeConfig;
use crate::gui::types::TransportState;
use crate::gui::visual_fx as fx;
use eframe::egui::{self, Frame, Margin, Pos2, RichText, Rounding, Stroke, Vec2};

/// Actions requested by user clicks in the global transport/control toolbar.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ToolbarActions {
    pub play: bool,
    pub stop: bool,
    pub export_wav: bool,
    pub open_autopitch: bool,
    pub quantize_snap: bool,
    pub fix_overlaps: bool,
}

pub fn draw_unified_toolbar(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    state: &mut TransportState,
    is_playing: bool,
    log_open: &mut bool,
    piano_roll: &mut PianoRollState,
) -> ToolbarActions {
    let mut actions = ToolbarActions::default();
    let touch_first = crate::gui::touch_first_layout(ui.ctx());
    let control_h = if touch_first { 38.0 } else { 26.0 };

    // Alguns controles do toolbar têm um tamanho mínimo próprio. Reforçamos
    // aqui a área de interação para que esses valores não deixem alvos
    // pequenos demais no celular.
    ui.spacing_mut().item_spacing = if touch_first {
        Vec2::new(7.0, 4.0)
    } else {
        Vec2::new(4.0, 0.0)
    };
    ui.spacing_mut().interact_size = if touch_first {
        Vec2::new(44.0, 44.0)
    } else {
        Vec2::new(26.0, control_h)
    };

    // Single horizontal strip with hairline dividers — no nested ScrollAreas,
    // no boxed cards, and no noisy hover glow halos.
    egui::ScrollArea::horizontal()
        .id_salt("toolbar_compact_scroll")
        .drag_to_scroll(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(8.0);

                // ── Zone 1: Transport Controls (Play / Stop) ──
                let time = ui.input(|input| input.time);
                let play_t = ui.ctx().animate_bool_with_time(
                    egui::Id::new("toolbar_play_state"),
                    is_playing,
                    transition_time(ui) * 1.4,
                );
                let play_bg = fx::lerp_color(
                    theme.c32_alpha(theme.bg_header, 0.88),
                    theme.c32_alpha(theme.accent_color, 0.24),
                    play_t,
                );
                let play_color =
                    fx::lerp_color(theme.text_primary_c32(), theme.accent_c32(), play_t);
                let play_stroke = Stroke::new(
                    0.8_f32,
                    fx::lerp_color(
                        theme.c32_alpha(theme.grid_line_sub, 0.70),
                        theme.accent_c32(),
                        play_t,
                    ),
                );
                let play_text = if is_playing { "⏸" } else { "▶" };

                let play_btn = egui::Button::new(
                    RichText::new(play_text)
                        .strong()
                        .size(12.5)
                        .color(play_color),
                )
                .min_size(Vec2::new(28.0, control_h))
                .fill(play_bg)
                .stroke(play_stroke)
                .rounding(Rounding::same(5.5));

                if ui
                    .add(play_btn)
                    .on_hover_text(lang.tr("Tocar / Pausar (Space)", "Play / Pause (Space)"))
                    .clicked()
                {
                    actions.play = true;
                }

                let stop_id = egui::Id::new("toolbar_stop_hover");
                let stop_hover_prev = ui.ctx().animate_bool_with_time(
                    stop_id,
                    ui.memory(|m| m.data.get_temp::<bool>(stop_id).unwrap_or(false)),
                    transition_time(ui),
                );
                let stop_color =
                    fx::lerp_color(theme.text_muted_c32(), theme.danger_c32(), stop_hover_prev);
                let stop_fill = fx::lerp_color(
                    theme.c32_alpha(theme.bg_header, 0.88),
                    fx::with_alpha(theme.danger_c32(), 0.16),
                    stop_hover_prev,
                );
                let stop_stroke = Stroke::new(
                    0.8_f32,
                    fx::lerp_color(
                        theme.c32_alpha(theme.grid_line_sub, 0.70),
                        fx::with_alpha(theme.danger_c32(), 0.65),
                        stop_hover_prev,
                    ),
                );
                let stop_btn = egui::Button::new(RichText::new("⏹").size(12.0).color(stop_color))
                    .min_size(Vec2::new(26.0, control_h))
                    .fill(stop_fill)
                    .stroke(stop_stroke)
                    .rounding(Rounding::same(5.5));

                let stop_response = ui.add(stop_btn).on_hover_text(lang.tr(
                    "Parar e retornar ao início (Esc)",
                    "Stop and return to start (Esc)",
                ));
                ui.memory_mut(|m| m.data.insert_temp(stop_id, stop_response.hovered()));
                if stop_response.clicked() {
                    actions.stop = true;
                }

                ui.add_space(4.0);

                // ── Zone 2: Recessed DAW LCD Display (Timecode · BPM · Activity) ──
                Frame::none()
                    .fill(theme.c32_alpha(theme.bg_canvas, 0.92))
                    .rounding(Rounding::same(6.0))
                    .stroke(Stroke::new(
                        0.7_f32,
                        theme.c32_alpha(theme.grid_line_sub, 0.55),
                    ))
                    .inner_margin(Margin::symmetric(8.0, 2.0))
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);

                            let time_color = fx::lerp_color(
                                theme.text_primary_c32(),
                                theme.accent_c32(),
                                play_t,
                            );
                            ui.add_sized(
                                [68.0, 20.0],
                                egui::Label::new(
                                    RichText::new(&state.playhead_time_str)
                                        .monospace()
                                        .strong()
                                        .size(11.5)
                                        .color(time_color),
                                ),
                            );

                            toolbar_divider(ui, theme, 14.0);

                            ui.add(
                                egui::DragValue::new(&mut state.bpm)
                                    .range(40.0..=300.0)
                                    .speed(0.5)
                                    .suffix(" BPM"),
                            )
                            .on_hover_text(
                                lang.tr(
                                    "Andamento (Batidas por Minuto)",
                                    "Tempo (Beats Per Minute)",
                                ),
                            );

                            let busy_t = ui.ctx().animate_bool_with_time(
                                egui::Id::new("toolbar_busy"),
                                state.busy,
                                transition_time(ui) * 2.0,
                            );
                            if busy_t > 0.01 {
                                let width = 42.0 * fx::ease_out_cubic(busy_t);
                                let (rect, response) = ui.allocate_exact_size(
                                    Vec2::new(width, 20.0),
                                    egui::Sense::hover(),
                                );
                                let painter = ui.painter_at(rect);
                                let accent = fx::with_alpha(theme.accent_c32(), busy_t);
                                fx::paint_orbit_spinner(
                                    &painter,
                                    Pos2::new(rect.left() + 8.0, rect.center().y),
                                    5.0,
                                    time,
                                    accent,
                                    state.motion,
                                );
                                painter.text(
                                    Pos2::new(rect.left() + 16.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    format!(
                                        "{:.0}%",
                                        state.render_progress.clamp(0.0, 1.0) * 100.0
                                    ),
                                    egui::FontId::monospace(9.5),
                                    accent,
                                );
                                response.on_hover_text(lang.tr("Renderizando…", "Rendering…"));
                            }
                        });
                    });

                toolbar_divider(ui, theme, 20.0);

                // ── Zone 3: Playback Modes (Loop, Metronome, Follow) ──
                let transport_toggles = [
                    (
                        &mut state.loop_enabled,
                        "Loop",
                        lang.tr("Repetir intervalo A–B", "Repeat A–B range"),
                        theme.accent_c32(),
                    ),
                    (
                        &mut state.metronome_enabled,
                        "Metr",
                        lang.tr("Ativar metrônomo", "Enable metronome"),
                        theme.playhead_c32(),
                    ),
                ];
                for (enabled, label, tooltip, active_color) in transport_toggles {
                    let toggle_id = egui::Id::new("transport_toggle").with(label);
                    let (fill, stroke, text_color) =
                        toggle_style(ui, theme, toggle_id, *enabled, active_color, 0.20);
                    let button =
                        egui::Button::new(RichText::new(label).size(10.5).color(text_color))
                            .min_size(Vec2::new(36.0, control_h))
                            .fill(fill)
                            .stroke(stroke)
                            .rounding(Rounding::same(5.5));
                    if ui.add(button).on_hover_text(tooltip).clicked() {
                        *enabled = !*enabled;
                    }
                }

                draw_follow_menu(ui, theme, lang, piano_roll);

                toolbar_divider(ui, theme, 20.0);

                // ── Zone 4: Project Actions (Pre-tunning, Export, More) ──
                if ui
                    .add(theme.secondary_button("Pre-tunning", 76.0))
                    .on_hover_text(lang.tr(
                        "Pre-tunning: Gerar curvas de afinação orgânicas",
                        "Pre-tunning: Generate organic pitch curves",
                    ))
                    .clicked()
                {
                    actions.open_autopitch = true;
                }

                if ui
                    .add(theme.primary_button(lang.tr("Exportar", "Export"), 66.0))
                    .on_hover_text(lang.tr(
                        "Exportar áudio (WAV, FLAC, RAW PCM)",
                        "Export audio (WAV, FLAC, RAW PCM)",
                    ))
                    .clicked()
                {
                    actions.export_wav = true;
                }

                draw_more_popover(ui, theme, lang, state, log_open, piano_roll, &mut actions);

                toolbar_divider(ui, theme, 20.0);

                // ── Zone 5: Master Monitoring Capsule + Volume ──
                draw_monitor_capsule(ui, theme, state, is_playing);

                ui.add_space(4.0);
                ui.label(
                    RichText::new("Vol")
                        .size(10.0)
                        .color(theme.text_muted_c32()),
                );
                ui.add_sized(
                    [56.0, 18.0],
                    egui::Slider::new(&mut state.master_volume, 0.0..=2.0)
                        .show_value(true)
                        .suffix("×"),
                )
                .on_hover_text(lang.tr("Volume Geral de Saída", "Master Output Volume"));

                ui.add_space(8.0);
            });
        });

    actions
}

fn draw_more_popover(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    state: &mut TransportState,
    log_open: &mut bool,
    piano_roll: &mut PianoRollState,
    actions: &mut ToolbarActions,
) {
    let more_btn = theme.icon_button("⋯");
    let more_response = ui.add(more_btn).on_hover_text(lang.tr(
        "Mais: seleção, loop A–B, contagem, escala, console…",
        "More: selection, A–B loop, count-in, scale, console…",
    ));

    let popup_id = ui.make_persistent_id("toolbar_more_popup");
    if more_response.clicked() {
        ui.memory_mut(|mem| mem.toggle_popup(popup_id));
    }

    egui::popup::popup_below_widget(
        ui,
        popup_id,
        &more_response,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_min_width(280.0);
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);

            // --- Loop & Selection ---
            ui.horizontal(|ui| {
                let (loop_bg, loop_color, loop_stroke) = if state.loop_enabled {
                    (
                        theme.c32_alpha(theme.accent_color, 0.25),
                        theme.accent_c32(),
                        Stroke::new(1.0_f32, theme.accent_c32()),
                    )
                } else {
                    (
                        theme.bg_header_c32(),
                        theme.text_muted_c32(),
                        Stroke::new(0.7_f32, theme.grid_line_sub_c32()),
                    )
                };
                let loop_btn =
                    egui::Button::new(RichText::new("Loop").size(10.5).color(loop_color))
                        .min_size(Vec2::new(38.0, 22.0))
                        .fill(loop_bg)
                        .stroke(loop_stroke)
                        .rounding(Rounding::same(5.0));
                if ui.add(loop_btn).clicked() {
                    state.loop_enabled = !state.loop_enabled;
                }

                let (sel_bg, sel_color, sel_stroke) = if state.preview_selection_only {
                    (
                        theme.c32_alpha(theme.note_fill, 0.25),
                        theme.note_fill_c32(),
                        Stroke::new(1.0_f32, theme.note_stroke_c32()),
                    )
                } else {
                    (
                        theme.bg_header_c32(),
                        theme.text_muted_c32(),
                        Stroke::new(0.7_f32, theme.grid_line_sub_c32()),
                    )
                };
                let sel_btn = egui::Button::new(RichText::new("Sel").size(10.5).color(sel_color))
                    .min_size(Vec2::new(32.0, 22.0))
                    .fill(sel_bg)
                    .stroke(sel_stroke)
                    .rounding(Rounding::same(5.0));
                if ui
                    .add(sel_btn)
                    .on_hover_text(lang.tr("Tocar Apenas Seleção", "Play Selection Only"))
                    .clicked()
                {
                    state.preview_selection_only = !state.preview_selection_only;
                }
            });

            // --- Loop A / B ---
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Loop A:")
                        .size(10.0)
                        .color(theme.text_muted_c32()),
                );
                ui.add_sized(
                    [52.0, 18.0],
                    egui::DragValue::new(&mut state.loop_start_ms)
                        .range(0.0..=3_600_000.0)
                        .speed(10.0)
                        .suffix("ms"),
                );
                ui.label(RichText::new("B:").size(10.0).color(theme.text_muted_c32()));
                ui.add_sized(
                    [52.0, 18.0],
                    egui::DragValue::new(&mut state.loop_end_ms)
                        .range(1.0..=3_600_000.0)
                        .speed(10.0)
                        .suffix("ms"),
                );
                if state.loop_end_ms <= state.loop_start_ms {
                    state.loop_end_ms = state.loop_start_ms + 1.0;
                }
            });

            ui.separator();

            // --- Metronome ---
            ui.horizontal(|ui| {
                ui.toggle_value(
                    &mut state.metronome_enabled,
                    lang.tr("Metrônomo", "Metronome"),
                );
                ui.label(
                    RichText::new(lang.tr("Contagem:", "Count-in:"))
                        .size(10.0)
                        .color(theme.text_muted_c32()),
                );
                ui.add_sized(
                    [38.0, 18.0],
                    egui::DragValue::new(&mut state.count_in_bars)
                        .range(0..=4)
                        .suffix(" c."),
                );
            });

            ui.separator();

            // --- Quantize & Fix Overlaps ---
            ui.horizontal(|ui| {
                let quant_btn =
                    egui::Button::new(RichText::new("Snap").size(10.5).color(theme.accent_c32()))
                        .min_size(Vec2::new(44.0, 22.0))
                        .fill(theme.c32_alpha(theme.accent_color, 0.15))
                        .stroke(Stroke::new(0.8_f32, theme.accent_c32()))
                        .rounding(Rounding::same(5.0));

                if ui
                    .add(quant_btn)
                    .on_hover_text(lang.tr("Alinhar notas para a grade", "Align notes to grid"))
                    .clicked()
                {
                    actions.quantize_snap = true;
                }

                let overlap_btn = egui::Button::new(
                    RichText::new(lang.tr("Sobreposição", "Overlap"))
                        .size(10.5)
                        .color(theme.note_fill_c32()),
                )
                .min_size(Vec2::new(44.0, 22.0))
                .fill(theme.c32_alpha(theme.note_fill, 0.15))
                .stroke(Stroke::new(0.8_f32, theme.note_stroke_c32()))
                .rounding(Rounding::same(5.0));

                if ui
                    .add(overlap_btn)
                    .on_hover_text(lang.tr("Corrigir notas sobrepostas", "Fix overlapping notes"))
                    .clicked()
                {
                    actions.fix_overlaps = true;
                }
            });

            ui.separator();

            // --- Scale Guide ---
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(lang.tr("Guia:", "Guide:"))
                        .size(10.5)
                        .strong()
                        .color(theme.accent_c32()),
                );

                let root_label = ROOT_NOTE_NAMES
                    .get(piano_roll.scale_root_key as usize)
                    .copied()
                    .unwrap_or("C");

                ui.menu_button(
                    RichText::new(root_label)
                        .size(10.5)
                        .color(theme.text_primary_c32()),
                    |ui| {
                        for (k_idx, k_name) in ROOT_NOTE_NAMES.iter().enumerate() {
                            if ui
                                .selectable_label(
                                    piano_roll.scale_root_key as usize == k_idx,
                                    *k_name,
                                )
                                .clicked()
                            {
                                piano_roll.scale_root_key = k_idx as u8;
                                ui.close_menu();
                            }
                        }
                    },
                );

                ui.menu_button(
                    RichText::new(piano_roll.active_scale.display_name())
                        .size(10.5)
                        .color(theme.accent_c32()),
                    |ui| {
                        for scale in MusicalScale::ALL {
                            if ui
                                .selectable_label(
                                    piano_roll.active_scale == scale,
                                    scale.display_name(),
                                )
                                .clicked()
                            {
                                piano_roll.active_scale = scale;
                                ui.close_menu();
                            }
                        }
                    },
                );
            });

            ui.separator();

            // --- Console ---
            ui.horizontal(|ui| {
                let log_bg = if *log_open {
                    theme.c32_alpha(theme.accent_color, 0.22)
                } else {
                    theme.bg_header_c32()
                };
                let log_text_color = if *log_open {
                    theme.accent_c32()
                } else {
                    theme.text_muted_c32()
                };

                let log_btn = egui::Button::new(
                    RichText::new(if *log_open { "Console ●" } else { "Console" })
                        .size(10.5)
                        .color(log_text_color),
                )
                .min_size(Vec2::new(66.0, 22.0))
                .fill(log_bg)
                .rounding(Rounding::same(5.0));

                if ui
                    .add(log_btn)
                    .on_hover_text(lang.tr(
                        "Abrir/Fechar console de renderização",
                        "Open/Close render console",
                    ))
                    .clicked()
                {
                    *log_open = !*log_open;
                }
            });
        },
    );
}
