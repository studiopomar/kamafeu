use crate::gui::piano_roll::state::PianoRollState;
use crate::gui::types::AnnotationSubTool;
use crate::project::model::{AnnotationKind, UPianoRollAnnotation};
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Rounding, Stroke, Vec2};

pub fn hit_test(
    annotation: &UPianoRollAnnotation,
    time_ms: f64,
    midi_pitch: f64,
    px_per_ms: f32,
    row_height: f32,
) -> bool {
    let distance_to_segment = |a: (f64, f64), b: (f64, f64)| {
        let point = (time_ms * px_per_ms as f64, midi_pitch * row_height as f64);
        let a = (a.0 * px_per_ms as f64, a.1 * row_height as f64);
        let b = (b.0 * px_per_ms as f64, b.1 * row_height as f64);
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let length_sq = dx * dx + dy * dy;
        let t = if length_sq > 0.0 {
            (((point.0 - a.0) * dx + (point.1 - a.1) * dy) / length_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let nearest = (a.0 + t * dx, a.1 + t * dy);
        ((point.0 - nearest.0).powi(2) + (point.1 - nearest.1).powi(2)).sqrt()
    };

    match &annotation.kind {
        AnnotationKind::Drawing { points, width, .. } => points.windows(2).any(|segment| {
            distance_to_segment(segment[0], segment[1]) <= (width * 2.0).max(12.0) as f64
        }),
        AnnotationKind::TextNote {
            time_ms: x,
            midi_pitch: y,
            text,
            font_size,
            ..
        } => {
            let anchor_x = x * px_per_ms as f64;
            let anchor_y = -y * row_height as f64;
            let point_x = time_ms * px_per_ms as f64;
            let point_y = -midi_pitch * row_height as f64;
            let width = text.chars().count() as f64 * (*font_size as f64 * 0.65) + 24.0;
            point_x >= anchor_x - 8.0
                && point_x <= anchor_x + width
                && point_y >= anchor_y - 8.0
                && point_y <= anchor_y + *font_size as f64 + 16.0
        }
        AnnotationKind::Geometry {
            start,
            end,
            width,
            shape,
            ..
        } => {
            let point = Pos2::new(
                (time_ms * px_per_ms as f64) as f32,
                (midi_pitch * row_height as f64) as f32,
            );
            let a = Pos2::new(
                (start.0 * px_per_ms as f64) as f32,
                (start.1 * row_height as f64) as f32,
            );
            let b = Pos2::new(
                (end.0 * px_per_ms as f64) as f32,
                (end.1 * row_height as f64) as f32,
            );
            let rect = Rect::from_two_pos(a, b).expand((width * 2.0).max(12.0));
            match shape {
                crate::project::model::AnnotationShape::Line => {
                    distance_to_segment(*start, *end) <= (width * 2.0).max(12.0) as f64
                }
                crate::project::model::AnnotationShape::Rectangle => rect.contains(point),
                crate::project::model::AnnotationShape::Ellipse => {
                    let bounds = Rect::from_two_pos(a, b).expand((width * 2.0).max(12.0));
                    bounds.contains(point)
                }
            }
        }
    }
}

pub fn world_to_screen(
    time_ms: f64,
    midi_pitch: f64,
    canvas_origin: Pos2,
    keyboard_width: f32,
    timeline_scroll_x: f32,
    px_per_ms: f32,
    grid_start_y: f32,
    max_midi: u8,
    row_height: f32,
) -> Pos2 {
    let x =
        canvas_origin.x + keyboard_width + (time_ms * px_per_ms as f64) as f32 - timeline_scroll_x;
    let y = grid_start_y + ((max_midi as f64 - midi_pitch) as f32 * row_height);
    Pos2::new(x, y)
}

pub fn draw_annotations(
    painter: &Painter,
    clip_rect: Rect,
    annotations: &[UPianoRollAnnotation],
    state: &PianoRollState,
    canvas_origin: Pos2,
    keyboard_width: f32,
    timeline_scroll_x: f32,
    px_per_ms: f32,
    grid_start_y: f32,
    max_midi: u8,
    row_height: f32,
) {
    if !state.show_annotations {
        return;
    }

    let default_pen_color = Color32::from_rgba_unmultiplied(
        state.active_annotation_color[0],
        state.active_annotation_color[1],
        state.active_annotation_color[2],
        state.active_annotation_color[3],
    );

    // 1. Desenha anotações persistidas do projeto
    for ann in annotations {
        match &ann.kind {
            AnnotationKind::Drawing {
                points,
                color,
                width,
                is_highlighter,
            } => {
                if points.len() < 2 {
                    continue;
                }
                let mut screen_pts = Vec::with_capacity(points.len());
                for pt in points {
                    screen_pts.push(world_to_screen(
                        pt.0,
                        pt.1,
                        canvas_origin,
                        keyboard_width,
                        timeline_scroll_x,
                        px_per_ms,
                        grid_start_y,
                        max_midi,
                        row_height,
                    ));
                }

                if *is_highlighter {
                    let highlight_color = Color32::from_rgba_unmultiplied(
                        color[0],
                        color[1],
                        color[2],
                        ((color[3] as f32) * 0.35) as u8,
                    );
                    let stroke_width = (width * 3.5).clamp(8.0, 24.0);
                    for window in screen_pts.windows(2) {
                        painter.line_segment(
                            [window[0], window[1]],
                            Stroke::new(stroke_width, highlight_color),
                        );
                    }
                } else {
                    let pen_color =
                        Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
                    for window in screen_pts.windows(2) {
                        painter.line_segment(
                            [window[0], window[1]],
                            Stroke::new(width.max(1.0), pen_color),
                        );
                    }
                }
            }
            AnnotationKind::TextNote {
                time_ms,
                midi_pitch,
                text,
                color,
                font_size,
                monospace,
            } => {
                let anchor = world_to_screen(
                    *time_ms,
                    *midi_pitch,
                    canvas_origin,
                    keyboard_width,
                    timeline_scroll_x,
                    px_per_ms,
                    grid_start_y,
                    max_midi,
                    row_height,
                );

                if !clip_rect.expand(100.0).contains(anchor) {
                    continue;
                }

                let card_padding = Vec2::new(8.0, 6.0);
                let galley = painter.layout_no_wrap(
                    text.clone(),
                    if *monospace {
                        egui::FontId::monospace((*font_size).clamp(8.0, 48.0))
                    } else {
                        egui::FontId::proportional((*font_size).clamp(8.0, 48.0))
                    },
                    Color32::from_gray(240),
                );
                let card_size = galley.size() + card_padding * 2.0;
                let card_rect = Rect::from_min_size(anchor, card_size.max(Vec2::new(60.0, 26.0)));

                // Sombra suave
                painter.rect_filled(
                    card_rect.translate(Vec2::new(1.5, 1.5)),
                    Rounding::same(5.0),
                    Color32::from_black_alpha(70),
                );
                // Fundo do Post-it / Sticky Note
                let card_bg = Color32::from_rgba_unmultiplied(
                    color[0].saturating_sub(40),
                    color[1].saturating_sub(40),
                    color[2].saturating_sub(40),
                    225,
                );
                painter.rect_filled(card_rect, Rounding::same(5.0), card_bg);
                painter.rect_stroke(
                    card_rect,
                    Rounding::same(5.0),
                    Stroke::new(1.0_f32, Color32::from_white_alpha(50)),
                );

                // Texto da anotação
                painter.galley(
                    card_rect.min + card_padding,
                    galley,
                    Color32::from_gray(245),
                );
            }
            AnnotationKind::Geometry {
                start,
                end,
                color,
                width,
                shape,
                filled: _,
            } => {
                let start = world_to_screen(
                    start.0,
                    start.1,
                    canvas_origin,
                    keyboard_width,
                    timeline_scroll_x,
                    px_per_ms,
                    grid_start_y,
                    max_midi,
                    row_height,
                );
                let end = world_to_screen(
                    end.0,
                    end.1,
                    canvas_origin,
                    keyboard_width,
                    timeline_scroll_x,
                    px_per_ms,
                    grid_start_y,
                    max_midi,
                    row_height,
                );
                let color = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
                paint_geometry(
                    painter,
                    start,
                    end,
                    *shape,
                    Stroke::new(width.max(1.0), color),
                );
            }
        }
    }

    // 2. Desenha o traço ativo do mouse em tempo real enquanto o usuário desenha
    if state.active_annotation_start.is_none() {
        if let Some(ref stroke_pts) = state.active_drawing_stroke {
            if stroke_pts.len() >= 2 {
                let color = match state.active_annotation_tool {
                    AnnotationSubTool::Highlighter => Color32::from_rgba_unmultiplied(
                        state.active_annotation_color[0],
                        state.active_annotation_color[1],
                        state.active_annotation_color[2],
                        ((state.active_annotation_color[3] as f32) * 0.40) as u8,
                    ),
                    _ => default_pen_color,
                };
                let stroke_width = match state.active_annotation_tool {
                    AnnotationSubTool::Highlighter => {
                        (state.active_annotation_width * 3.5).clamp(8.0, 24.0)
                    }
                    _ => state.active_annotation_width.max(1.0),
                };

                let mut screen_pts = Vec::with_capacity(stroke_pts.len());
                for pt in stroke_pts {
                    screen_pts.push(world_to_screen(
                        pt.0,
                        pt.1,
                        canvas_origin,
                        keyboard_width,
                        timeline_scroll_x,
                        px_per_ms,
                        grid_start_y,
                        max_midi,
                        row_height,
                    ));
                }

                for window in screen_pts.windows(2) {
                    painter.line_segment([window[0], window[1]], Stroke::new(stroke_width, color));
                }
            }
        }
    }

    if let Some(start) = state.active_annotation_start {
        let end = state
            .active_drawing_stroke
            .as_ref()
            .and_then(|points| points.last().copied())
            .unwrap_or(start);
        let to_screen = |point: (f64, f64)| {
            world_to_screen(
                point.0,
                point.1,
                canvas_origin,
                keyboard_width,
                timeline_scroll_x,
                px_per_ms,
                grid_start_y,
                max_midi,
                row_height,
            )
        };
        let color = Color32::from_rgba_unmultiplied(
            state.active_annotation_color[0],
            state.active_annotation_color[1],
            state.active_annotation_color[2],
            state.active_annotation_color[3],
        );
        let shape = match state.active_annotation_tool {
            AnnotationSubTool::Line => crate::project::model::AnnotationShape::Line,
            AnnotationSubTool::Rectangle => crate::project::model::AnnotationShape::Rectangle,
            AnnotationSubTool::Ellipse => crate::project::model::AnnotationShape::Ellipse,
            _ => return,
        };
        paint_geometry(
            painter,
            to_screen(start),
            to_screen(end),
            shape,
            Stroke::new(state.active_annotation_width.max(1.0), color),
        );
    }
}

fn paint_geometry(
    painter: &Painter,
    start: Pos2,
    end: Pos2,
    shape: crate::project::model::AnnotationShape,
    stroke: Stroke,
) {
    match shape {
        crate::project::model::AnnotationShape::Line => {
            painter.line_segment([start, end], stroke);
        }
        crate::project::model::AnnotationShape::Rectangle => {
            painter.rect_stroke(Rect::from_two_pos(start, end), Rounding::ZERO, stroke);
        }
        crate::project::model::AnnotationShape::Ellipse => {
            let rect = Rect::from_two_pos(start, end);
            let center = rect.center();
            let radii = rect.size() * 0.5;
            let points: Vec<Pos2> = (0..48)
                .map(|index| {
                    let angle = index as f32 / 48.0 * std::f32::consts::TAU;
                    Pos2::new(
                        center.x + radii.x * angle.cos(),
                        center.y + radii.y * angle.sin(),
                    )
                })
                .collect();
            for index in 0..points.len() {
                painter.line_segment([points[index], points[(index + 1) % points.len()]], stroke);
            }
        }
    }
}
