use super::{paint_selection_slider, toggle_style};
use crate::gui::piano_roll::state::{EditorCommand, PianoRollState};
use crate::gui::theme::ThemeConfig;
use crate::gui::types::{AnnotationSubTool, ChordQuality, EditTool, GridSnapOption, PitchSubTool};
use eframe::egui::{self, Frame, Margin, RichText, Rounding, Stroke, Vec2};

/// Envelope batch actions offered by the piano-roll "Envelopes ▾" menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeMenuAction {
    Acpt,
    P2P3,
    P1P4,
    Opt,
    Reset,
}

impl EnvelopeMenuAction {
    pub const ALL: [Self; 5] = [Self::Acpt, Self::P2P3, Self::P1P4, Self::Opt, Self::Reset];

    fn label(self, lang: crate::config::AppLanguage) -> &'static str {
        match self {
            Self::Acpt => lang.tr("Crossfade automático (ACPT)", "Auto crossfade (ACPT)"),
            Self::P2P3 => lang.tr("Suavizar transições (P2P3)", "Smooth transitions (P2P3)"),
            Self::P1P4 => lang.tr("Zerar margens (P1P4)", "Zero margins (P1P4)"),
            Self::Opt => lang.tr(
                "Otimizar proporcionalmente (OPT)",
                "Optimize proportionally (OPT)",
            ),
            Self::Reset => lang.tr(
                "Restaurar padrão UTAU (RESET)",
                "Reset to UTAU default (RESET)",
            ),
        }
    }

    fn tooltip(self, lang: crate::config::AppLanguage) -> &'static str {
        match self {
            Self::Acpt => lang.tr(
                "Ajusta os envelopes ao overlap de cada nota.",
                "Fits envelopes to each note's overlap.",
            ),
            Self::P2P3 => lang.tr(
                "Suaviza o overlap entre notas e fonemas VC/CV.",
                "Smooths overlap between notes and VC/CV phonemes.",
            ),
            Self::P1P4 => lang.tr("Define p1 = 0 e p4 = 0.", "Sets p1 = 0 and p4 = 0."),
            Self::Opt => lang.tr(
                "Otimiza envelopes e transições proporcionalmente à duração.",
                "Optimizes envelopes and transitions proportionally to duration.",
            ),
            Self::Reset => lang.tr(
                "Volta aos envelopes padrão UTAU (5/35/0/35).",
                "Restores default UTAU envelopes (5/35/0/35).",
            ),
        }
    }
}

pub fn draw_piano_roll_header(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    piano_roll: &mut PianoRollState,
    grid_snap: &mut GridSnapOption,
    bpm: f64,
) -> Option<EnvelopeMenuAction> {
    let mut chosen_envelope_action = None;
    let header_response = Frame::none()
        .fill(theme.c32_alpha(theme.bg_panel, 0.96))
        .inner_margin(Margin::symmetric(6.0, 3.0))
        .show(ui, |ui| {
            ui.set_min_height(28.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);

                // Segmented pill housing the 9 piano-roll edit tools.
                Frame::none()
                    .fill(theme.c32_alpha(theme.bg_canvas, 0.88))
                    .rounding(Rounding::same(6.0))
                    .stroke(Stroke::new(
                        0.7_f32,
                        theme.c32_alpha(theme.grid_line_sub, 0.45),
                    ))
                    .inner_margin(Margin::symmetric(2.0, 2.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(1.0, 0.0);
                            let tools = [
                                (
                                    EditTool::Pointer,
                                    "↖",
                                    "Selecionar e mover (1 / V)",
                                    "Select and move (1 / V)",
                                ),
                                (
                                    EditTool::Pencil,
                                    "✎",
                                    "Inserir notas (2 / N)",
                                    "Draw notes (2 / N)",
                                ),
                                (
                                    EditTool::Brush,
                                    "▤",
                                    "Pincel contínuo quantizado (3 / B)",
                                    "Continuous quantized brush (3 / B)",
                                ),
                                (
                                    EditTool::PitchDraw,
                                    "∿",
                                    "Desenhar pitch (4 / P)",
                                    "Draw pitch (4 / P)",
                                ),
                                (
                                    EditTool::Slice,
                                    "✂",
                                    "Cortar notas (5 / C)",
                                    "Split notes (5 / C)",
                                ),
                                (
                                    EditTool::Eraser,
                                    "⌫",
                                    "Apagar notas (6 / E)",
                                    "Erase notes (6 / E)",
                                ),
                                (
                                    EditTool::Annotation,
                                    "A",
                                    "Anotações (7 / D)",
                                    "Annotations (7 / D)",
                                ),
                                (
                                    EditTool::Chord,
                                    "C+",
                                    "Carimbar acorde (8)",
                                    "Stamp chord (8)",
                                ),
                                (
                                    EditTool::Audition,
                                    "♪",
                                    "Ouvir altura (9)",
                                    "Audition pitch (9)",
                                ),
                            ];
                            let mut selected_rect = None;
                            for (tool, icon, tip_pt, tip_en) in tools {
                                let active = piano_roll.active_tool == tool;
                                let (fill, _, text) = toggle_style(
                                    ui,
                                    theme,
                                    egui::Id::new("tool_btn").with(icon),
                                    active,
                                    theme.accent_c32(),
                                    0.18,
                                );
                                let response = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(icon).size(14.0).color(text),
                                        )
                                        .min_size(Vec2::new(28.0, 24.0))
                                        .fill(fill)
                                        .stroke(Stroke::NONE)
                                        .rounding(Rounding::same(4.5)),
                                    )
                                    .on_hover_text(lang.tr(tip_pt, tip_en));
                                if active {
                                    selected_rect = Some(response.rect);
                                }
                                if response.clicked() {
                                    piano_roll.active_tool = tool;
                                }
                            }
                            paint_selection_slider(ui, theme, "edit_tools", selected_rect);
                        });
                    });

                if piano_roll.active_tool == EditTool::Chord {
                    ui.separator();
                    egui::ComboBox::from_id_salt("piano_roll_chord_quality")
                        .selected_text(piano_roll.chord_quality.label(lang))
                        .width(104.0)
                        .show_ui(ui, |ui| {
                            for quality in ChordQuality::ALL {
                                ui.selectable_value(
                                    &mut piano_roll.chord_quality,
                                    quality,
                                    quality.label(lang),
                                );
                            }
                        });
                }

                if piano_roll.active_tool == EditTool::Annotation {
                    draw_annotation_subtools(ui, theme, lang, piano_roll);
                }

                if piano_roll.active_tool == EditTool::PitchDraw {
                    draw_pitch_subtools(ui, theme, lang, &mut piano_roll.pitch_sub_tool);
                }

                ui.separator();
                let env_color = if piano_roll.show_envelope_handles {
                    theme.accent_c32()
                } else {
                    theme.text_muted_c32()
                };
                ui.menu_button(
                    RichText::new(lang.tr("Envelopes ▾", "Envelopes ▾"))
                        .size(10.0)
                        .color(env_color),
                    |ui| {
                        ui.set_min_width(220.0);
                        ui.checkbox(
                            &mut piano_roll.show_envelope_handles,
                            lang.tr(
                                "Mostrar alças de envelope nas notas (O)",
                                "Show envelope handles on notes (O)",
                            ),
                        );
                        ui.separator();
                        for action in EnvelopeMenuAction::ALL {
                            if ui
                                .button(action.label(lang))
                                .on_hover_text(action.tooltip(lang))
                                .clicked()
                            {
                                chosen_envelope_action = Some(action);
                                ui.close_menu();
                            }
                        }
                    },
                )
                .response
                .on_hover_text(lang.tr(
                    "Envelopes de volume e crossfades UTAU",
                    "UTAU volume envelopes and crossfades",
                ));

                ui.separator();
                ui.label(
                    RichText::new(lang.tr("Grade", "Grid"))
                        .size(9.5)
                        .color(theme.text_muted_c32()),
                );
                let snap_options = [
                    (GridSnapOption::Auto, lang.tr("Auto", "Auto")),
                    (GridSnapOption::Freeform, lang.tr("Livre", "Off")),
                    (GridSnapOption::Snap1_1, "1/1"),
                    (GridSnapOption::Snap1_2, "1/2"),
                    (GridSnapOption::Snap1_4, "1/4"),
                    (GridSnapOption::Snap1_8, "1/8"),
                    (GridSnapOption::Snap1_16, "1/16"),
                    (GridSnapOption::Snap1_32, "1/32"),
                    (GridSnapOption::Snap1_64, "1/64"),
                    (GridSnapOption::Snap1_128, "1/128"),
                    (GridSnapOption::Snap1_4T, "1/4T"),
                    (GridSnapOption::Snap1_8T, "1/8T"),
                    (GridSnapOption::Snap1_16T, "1/16T"),
                    (GridSnapOption::Snap1_32T, "1/32T"),
                    (GridSnapOption::Snap1_64T, "1/64T"),
                    (GridSnapOption::Snap1_5, "1/5"),
                    (GridSnapOption::Snap1_10, "1/10"),
                    (GridSnapOption::Snap1_20, "1/20"),
                    (GridSnapOption::Snap1_40, "1/40"),
                    (GridSnapOption::Snap1_80, "1/80"),
                ];
                egui::ComboBox::from_id_salt("piano_roll_grid_snap")
                    .selected_text(grid_snap.resolved_label_for(bpm, piano_roll.px_per_ms, lang))
                    .width(72.0)
                    .show_ui(ui, |ui| {
                        for (option, label) in snap_options {
                            ui.selectable_value(grid_snap, option, label);
                        }
                    });
                ui.add_space(4.0);
            });
        });
    let header_rect = header_response.response.rect;
    ui.painter().line_segment(
        [header_rect.left_bottom(), header_rect.right_bottom()],
        Stroke::new(0.7_f32, theme.c32_alpha(theme.grid_line_sub, 0.50)),
    );
    chosen_envelope_action
}

fn draw_annotation_subtools(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    piano_roll: &mut PianoRollState,
) {
    ui.separator();
    let annotation_tools = [
        (AnnotationSubTool::Pen, lang.tr("Traço", "Pen")),
        (
            AnnotationSubTool::Highlighter,
            lang.tr("Marca-texto", "Highlighter"),
        ),
        (AnnotationSubTool::Line, lang.tr("Linha", "Line")),
        (
            AnnotationSubTool::Rectangle,
            lang.tr("Retângulo", "Rectangle"),
        ),
        (AnnotationSubTool::Ellipse, lang.tr("Elipse", "Ellipse")),
        (AnnotationSubTool::TextNote, lang.tr("Texto", "Text")),
        (AnnotationSubTool::Number, lang.tr("Número", "Number")),
        (
            AnnotationSubTool::Countdown,
            lang.tr("Contagem", "Countdown"),
        ),
        (AnnotationSubTool::Eraser, lang.tr("Borracha", "Eraser")),
    ];
    let selected = annotation_tools
        .iter()
        .find(|(tool, _)| *tool == piano_roll.active_annotation_tool)
        .map(|(_, label)| *label)
        .unwrap_or("Traço");
    egui::ComboBox::from_id_salt("piano_roll_annotation_tool")
        .selected_text(selected)
        .width(96.0)
        .show_ui(ui, |ui| {
            for (tool, label) in annotation_tools {
                ui.selectable_value(&mut piano_roll.active_annotation_tool, tool, label);
            }
        });
    match piano_roll.active_annotation_tool {
        AnnotationSubTool::TextNote => {
            ui.add(
                egui::TextEdit::singleline(&mut piano_roll.annotation_text)
                    .desired_width(90.0)
                    .hint_text(lang.tr("Texto", "Text")),
            );
            egui::ComboBox::from_id_salt("piano_roll_annotation_font")
                .selected_text(if piano_roll.annotation_font_monospace {
                    "Mono"
                } else {
                    "Sans"
                })
                .width(58.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut piano_roll.annotation_font_monospace, false, "Sans");
                    ui.selectable_value(&mut piano_roll.annotation_font_monospace, true, "Mono");
                });
            ui.add(egui::Slider::new(&mut piano_roll.annotation_font_size, 8.0..=32.0).text("px"));
        }
        AnnotationSubTool::Number => {
            ui.add(egui::DragValue::new(&mut piano_roll.annotation_next_number).range(0..=9999));
        }
        AnnotationSubTool::Countdown => {
            ui.add(
                egui::Slider::new(&mut piano_roll.annotation_countdown_bars, 1..=8)
                    .text(lang.tr("compassos", "bars")),
            );
        }
        AnnotationSubTool::Pen
        | AnnotationSubTool::Highlighter
        | AnnotationSubTool::Line
        | AnnotationSubTool::Rectangle
        | AnnotationSubTool::Ellipse => {
            ui.add(
                egui::Slider::new(&mut piano_roll.active_annotation_width, 1.0..=10.0)
                    .text(lang.tr("traço", "width")),
            );
        }
        AnnotationSubTool::Eraser => {
            ui.label(lang.tr("Clique e arraste para apagar", "Click and drag to erase"));
        }
    }
    for color in [
        [255, 140, 60, 220],
        [240, 80, 90, 220],
        [80, 180, 255, 220],
        [100, 210, 145, 220],
        [245, 220, 100, 220],
        [240, 240, 240, 220],
    ] {
        let color32 = egui::Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
        if ui
            .add(
                egui::Button::new(" ")
                    .min_size(Vec2::new(14.0, 18.0))
                    .fill(color32)
                    .stroke(Stroke::new(1.0_f32, theme.text_muted_c32())),
            )
            .on_hover_text(lang.tr("Cor da anotação", "Annotation color"))
            .clicked()
        {
            piano_roll.active_annotation_color = color;
        }
    }
    if ui
        .button("↶")
        .on_hover_text(lang.tr(
            "Desfazer anotação (Ctrl/Cmd+Z)",
            "Undo annotation (Ctrl/Cmd+Z)",
        ))
        .clicked()
    {
        piano_roll.pending_commands.push(EditorCommand::Undo);
    }
}

fn draw_pitch_subtools(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    pitch_sub_tool: &mut PitchSubTool,
) {
    ui.separator();
    let pitch_modes = [
        (
            PitchSubTool::Freehand,
            "Livre",
            "Freehand",
            lang.tr(
                "Desenhar a curva base; clique nela para inserir um ponto.",
                "Draw the base curve; click it to insert a point.",
            ),
        ),
        (
            PitchSubTool::Line,
            "Reta",
            "Line",
            lang.tr("Desenhar um segmento reto.", "Draw a straight segment."),
        ),
        (
            PitchSubTool::Smooth,
            "Suave",
            "Smooth",
            lang.tr("Suavizar pontos existentes.", "Smooth existing points."),
        ),
        (
            PitchSubTool::Vibrato,
            "Vibrato",
            "Vibrato",
            lang.tr(
                "Arraste do início desejado até o fim da nota; a altura do gesto define a profundidade.",
                "Drag from the desired start to the note end; vertical movement sets depth.",
            ),
        ),
    ];
    for (tool, label_pt, label_en, tooltip) in pitch_modes {
        let selected = *pitch_sub_tool == tool;
        let label = lang.tr(label_pt, label_en);
        let response = ui
            .add(
                egui::Button::new(RichText::new(label).size(10.0).strong().color(if selected {
                    theme.accent_c32()
                } else {
                    theme.text_muted_c32()
                }))
                .min_size(Vec2::new(42.0, 23.0))
                .fill(theme.c32_alpha(theme.accent_color, if selected { 0.20 } else { 0.035 }))
                .stroke(Stroke::new(
                    if selected { 0.9_f32 } else { 0.4_f32 },
                    theme.c32_alpha(theme.accent_color, if selected { 0.82 } else { 0.18 }),
                ))
                .rounding(Rounding::same(5.0)),
            )
            .on_hover_text(tooltip);
        if response.clicked() {
            *pitch_sub_tool = tool;
        }
    }
    ui.separator();
    ui.label(
        RichText::new("━ Base")
            .color(theme.pitch_curve_c32())
            .strong(),
    )
    .on_hover_text(lang.tr("Curva base de pitch", "Base pitch curve"));
    ui.label(RichText::new("╌ Vib.").color(theme.accent_c32()).strong())
        .on_hover_text(lang.tr(
            "Resultado do vibrato; ajuste separado da curva base",
            "Vibrato result; edited separately from the base curve",
        ));
}
