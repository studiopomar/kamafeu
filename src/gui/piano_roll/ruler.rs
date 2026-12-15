use super::*;

fn format_timeline_time(ms: f64) -> String {
    let total_ms = ms.max(0.0).round() as u64;
    let minutes = total_ms / 60_000;
    let seconds = (total_ms / 1_000) % 60;
    let millis = total_ms % 1_000;
    format!("{minutes}:{seconds:02}.{millis:03}")
}

fn marker_color(value: Option<&str>, theme: &ThemeConfig) -> Color32 {
    let Some(value) = value else {
        return theme.marker_c32();
    };
    let bytes = value.as_bytes();
    if bytes.len() == 7 && bytes.first() == Some(&b'#') {
        let parse = |start| {
            std::str::from_utf8(&bytes[start..start + 2])
                .ok()
                .and_then(|chunk| u8::from_str_radix(chunk, 16).ok())
        };
        if let (Some(red), Some(green), Some(blue)) = (parse(1), parse(3), parse(5)) {
            return Color32::from_rgb(red, green, blue);
        }
    }
    theme.marker_c32()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    ui: &mut egui::Ui,
    state: &mut PianoRollState,
    theme: &ThemeConfig,
    markers: &[UProjectMarker],
    sections: &[UProjectSection],
    ruler_height: f32,
    keyboard_width: f32,
    timeline_scroll_x: f32,
    total_canvas_ms: f64,
    snap_option: GridSnapOption,
    bpm: f64,
    time_signature_numerator: u8,
    time_signature_denominator: u8,
    lang: crate::config::AppLanguage,
    on_playhead_scrubbed: &mut dyn FnMut(f64),
) -> Rect {
    let (ruler_rect, _ruler_resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), ruler_height),
        Sense::click_and_drag(),
    );

    let ruler_painter = ui.painter_at(ruler_rect);
    ruler_painter.rect_filled(ruler_rect, Rounding::ZERO, theme.bg_header_c32());
    ruler_painter.line_segment(
        [
            Pos2::new(ruler_rect.min.x, ruler_rect.max.y),
            Pos2::new(ruler_rect.max.x, ruler_rect.max.y),
        ],
        Stroke::new(1.5_f32, theme.grid_line_bar_c32()),
    );

    let corner_rect = Rect::from_min_max(
        Pos2::new(ruler_rect.min.x, ruler_rect.min.y),
        Pos2::new(ruler_rect.min.x + keyboard_width, ruler_rect.max.y),
    );
    ruler_painter.rect_filled(corner_rect, Rounding::ZERO, theme.bg_panel_c32());
    ruler_painter.text(
        Pos2::new(
            ruler_rect.min.x + 8.0,
            ruler_rect.min.y + ruler_height * 0.5,
        ),
        egui::Align2::LEFT_CENTER,
        "TIME",
        egui::FontId::proportional(10.0),
        theme.accent_c32(),
    );

    let beat_ms = 60000.0 / bpm * 4.0 / f64::from(time_signature_denominator.max(1));
    let bar_ms = beat_ms * f64::from(time_signature_numerator.max(1));
    let ruler_visible_width = (ruler_rect.width() - keyboard_width).max(1.0);
    let ruler_start_ms = (timeline_scroll_x / state.px_per_ms).max(0.0) as f64;
    let ruler_end_ms = ruler_start_ms + (ruler_visible_width / state.px_per_ms) as f64 + bar_ms;
    let first_second = (ruler_start_ms / 1_000.0).floor().max(0.0) as u64;
    let mut tick_ms = first_second as f64 * 1_000.0;

    while tick_ms < total_canvas_ms.min(ruler_end_ms) {
        let x = ruler_rect.min.x + keyboard_width + (tick_ms * state.px_per_ms as f64) as f32
            - timeline_scroll_x;
        if x >= ruler_rect.min.x + keyboard_width && x <= ruler_rect.max.x + 200.0 {
            let is_bar = ((tick_ms / bar_ms).round() - (tick_ms / bar_ms)).abs() < 1e-6;
            ruler_painter.line_segment(
                [
                    Pos2::new(x, ruler_rect.min.y + if is_bar { 10.0 } else { 16.0 }),
                    Pos2::new(x, ruler_rect.max.y),
                ],
                Stroke::new(
                    if is_bar { 1.25_f32 } else { 0.7_f32 },
                    if is_bar {
                        theme.grid_line_bar_c32()
                    } else {
                        theme.grid_line_sub_c32()
                    },
                ),
            );

            ruler_painter.text(
                Pos2::new(x + 4.0, ruler_rect.min.y + 4.0),
                egui::Align2::LEFT_TOP,
                format_timeline_time(tick_ms),
                egui::FontId::proportional(11.0),
                theme.text_primary_c32(),
            );
        }

        tick_ms += 1_000.0;
    }

    // Arrangement sections live independently from notes. Their quiet bands
    // make song structure visible without obscuring beat labels or markers.
    let mut jumped_to_marker = false;
    for (section_index, section) in sections.iter().enumerate() {
        let start_x =
            ruler_rect.min.x + keyboard_width + (section.start_ms * state.px_per_ms as f64) as f32
                - timeline_scroll_x;
        let end_x =
            ruler_rect.min.x + keyboard_width + (section.end_ms * state.px_per_ms as f64) as f32
                - timeline_scroll_x;
        let section_rect = Rect::from_min_max(
            Pos2::new(
                start_x.max(ruler_rect.min.x + keyboard_width),
                ruler_rect.min.y + 1.0,
            ),
            Pos2::new(end_x.min(ruler_rect.max.x), ruler_rect.max.y - 1.0),
        );
        if section_rect.is_positive() {
            let color = marker_color(section.color.as_deref(), theme);
            ruler_painter.rect_filled(
                section_rect,
                Rounding::same(2.0),
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 34),
            );
            ruler_painter.text(
                Pos2::new(section_rect.min.x + 4.0, section_rect.center().y),
                egui::Align2::LEFT_CENTER,
                &section.name,
                egui::FontId::proportional(9.0),
                Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 210),
            );
            let section_response = ui.interact(
                section_rect,
                ui.make_persistent_id(("project_section", section_index)),
                Sense::click(),
            );
            if section_response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if section_response.clicked() {
                state.playhead_ms = section.start_ms;
                state.is_scrubbing_ruler = false;
                on_playhead_scrubbed(section.start_ms);
                jumped_to_marker = true;
            }
        }
    }

    // Arrangement markers live in the project timeline, independently of the
    // current vocal part. Compact flags keep sections readable without
    // competing with measure labels or loop handles.
    for (marker_index, marker) in markers.iter().enumerate() {
        let x = ruler_rect.min.x
            + keyboard_width
            + (marker.position_ms * state.px_per_ms as f64) as f32
            - timeline_scroll_x;
        if x < ruler_rect.min.x + keyboard_width || x > ruler_rect.max.x {
            continue;
        }
        let color = marker_color(marker.color.as_deref(), theme);
        ruler_painter.line_segment(
            [
                Pos2::new(x, ruler_rect.min.y + 1.0),
                Pos2::new(x, ruler_rect.max.y),
            ],
            Stroke::new(1.25_f32, color),
        );
        let flag = [
            Pos2::new(x + 1.0, ruler_rect.min.y + 2.0),
            Pos2::new(x + 9.0, ruler_rect.min.y + 5.5),
            Pos2::new(x + 1.0, ruler_rect.min.y + 9.0),
        ];
        ruler_painter.add(egui::Shape::convex_polygon(
            flag.to_vec(),
            color,
            Stroke::NONE,
        ));
        ruler_painter.text(
            Pos2::new(x + 11.0, ruler_rect.min.y + 3.0),
            egui::Align2::LEFT_TOP,
            &marker.name,
            egui::FontId::proportional(9.0),
            color,
        );
        let marker_response = ui.interact(
            Rect::from_min_max(
                Pos2::new(x - 6.0, ruler_rect.min.y),
                Pos2::new(x + 12.0, ruler_rect.max.y),
            ),
            ui.make_persistent_id(("project_marker", marker_index)),
            Sense::click(),
        );
        if marker_response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if marker_response.clicked() {
            state.playhead_ms = marker.position_ms;
            state.is_scrubbing_ruler = false;
            on_playhead_scrubbed(marker.position_ms);
            jumped_to_marker = true;
        }
    }

    // Draw Loop Region on Ruler with Draggable In/Out Pins
    let mut loop_in_pin_rect = None;
    let mut loop_out_pin_rect = None;
    let mut loop_window_rect = None;

    if state.loop_end_ms > state.loop_start_ms {
        let loop_start_x = ruler_rect.min.x
            + keyboard_width
            + (state.loop_start_ms * state.px_per_ms as f64) as f32
            - timeline_scroll_x;
        let loop_end_x =
            ruler_rect.min.x + keyboard_width + (state.loop_end_ms * state.px_per_ms as f64) as f32
                - timeline_scroll_x;

        let left_bound = ruler_rect.min.x + keyboard_width;
        let right_bound = ruler_rect.max.x;

        let visible_loop_left = loop_start_x.clamp(left_bound, right_bound);
        let visible_loop_right = loop_end_x.clamp(left_bound, right_bound);

        if visible_loop_right > visible_loop_left {
            let loop_banner_rect = Rect::from_min_max(
                Pos2::new(visible_loop_left, ruler_rect.min.y + 1.0),
                Pos2::new(visible_loop_right, ruler_rect.max.y - 1.0),
            );
            loop_window_rect = Some(loop_banner_rect);
            let banner_bg = if state.loop_enabled {
                theme.c32_alpha(theme.semantic.loop_region, 0.20)
            } else {
                theme.c32_alpha(theme.text_muted, 0.10)
            };
            ruler_painter.rect_filled(loop_banner_rect, theme.ui_rounding(), banner_bg);

            // Shimmer / linha de topo na janela de loop
            let top_strip = Rect::from_min_max(
                Pos2::new(visible_loop_left, ruler_rect.min.y + 1.0),
                Pos2::new(visible_loop_right, ruler_rect.min.y + 3.5),
            );
            let strip_color = if state.loop_enabled {
                theme.loop_region_c32()
            } else {
                theme.text_muted_c32()
            };
            ruler_painter.rect_filled(top_strip, Rounding::same(1.0), strip_color);
        }

        let marker_color = if state.loop_enabled {
            theme.loop_region_c32()
        } else {
            theme.text_muted_c32()
        };

        // Loop Start Pin [
        if loop_start_x >= left_bound - 8.0 && loop_start_x <= right_bound + 8.0 {
            let pin_rect = Rect::from_min_size(
                Pos2::new(loop_start_x - 1.0, ruler_rect.min.y + 1.0),
                Vec2::new(14.0, ruler_rect.height() - 2.0),
            );
            loop_in_pin_rect = Some(pin_rect);

            ruler_painter.rect_filled(
                pin_rect,
                Rounding {
                    nw: 3.0,
                    ne: 0.0,
                    sw: 3.0,
                    se: 0.0,
                },
                Color32::from_rgba_unmultiplied(
                    marker_color.r(),
                    marker_color.g(),
                    marker_color.b(),
                    90,
                ),
            );
            ruler_painter.line_segment(
                [
                    Pos2::new(loop_start_x, ruler_rect.min.y + 1.0),
                    Pos2::new(loop_start_x, ruler_rect.max.y - 1.0),
                ],
                Stroke::new(2.5_f32, marker_color),
            );
            ruler_painter.text(
                Pos2::new(loop_start_x + 3.0, ruler_rect.min.y + 3.0),
                egui::Align2::LEFT_TOP,
                "[",
                egui::FontId::monospace(11.0),
                marker_color,
            );
        }

        // Loop End Pin ]
        if loop_end_x >= left_bound - 8.0 && loop_end_x <= right_bound + 8.0 {
            let pin_rect = Rect::from_min_size(
                Pos2::new(loop_end_x - 13.0, ruler_rect.min.y + 1.0),
                Vec2::new(14.0, ruler_rect.height() - 2.0),
            );
            loop_out_pin_rect = Some(pin_rect);

            ruler_painter.rect_filled(
                pin_rect,
                Rounding {
                    nw: 0.0,
                    ne: 3.0,
                    sw: 0.0,
                    se: 3.0,
                },
                Color32::from_rgba_unmultiplied(
                    marker_color.r(),
                    marker_color.g(),
                    marker_color.b(),
                    90,
                ),
            );
            ruler_painter.line_segment(
                [
                    Pos2::new(loop_end_x, ruler_rect.min.y + 1.0),
                    Pos2::new(loop_end_x, ruler_rect.max.y - 1.0),
                ],
                Stroke::new(2.5_f32, marker_color),
            );
            ruler_painter.text(
                Pos2::new(loop_end_x - 4.0, ruler_rect.min.y + 3.0),
                egui::Align2::RIGHT_TOP,
                "]",
                egui::FontId::monospace(11.0),
                marker_color,
            );
        }
    }

    let ruler_playhead_x =
        ruler_rect.min.x + keyboard_width + (state.playhead_ms * state.px_per_ms as f64) as f32
            - timeline_scroll_x;
    if ruler_playhead_x >= ruler_rect.min.x + keyboard_width && ruler_playhead_x <= ruler_rect.max.x
    {
        let tri = vec![
            Pos2::new(ruler_playhead_x - 3.5, ruler_rect.min.y + 1.0),
            Pos2::new(ruler_playhead_x + 3.5, ruler_rect.min.y + 1.0),
            Pos2::new(ruler_playhead_x, ruler_rect.min.y + 11.0),
        ];
        ruler_painter.add(egui::Shape::convex_polygon(
            tri,
            theme.playhead_c32(),
            Stroke::new(0.8_f32, theme.text_primary_c32()),
        ));
        ruler_painter.line_segment(
            [
                Pos2::new(ruler_playhead_x, ruler_rect.min.y + 10.0),
                Pos2::new(ruler_playhead_x, ruler_rect.max.y),
            ],
            Stroke::new(1.0_f32, theme.playhead_c32()),
        );
    }

    // Botão ícone compacto de Maximizar / Restaurar no canto da régua
    let max_btn_size = 22.0_f32;
    let max_btn_rect = Rect::from_center_size(
        Pos2::new(ruler_rect.max.x - 16.0, ruler_rect.center().y),
        Vec2::splat(max_btn_size),
    );

    let max_btn_resp = ui.interact(
        max_btn_rect,
        ui.make_persistent_id("piano_roll_maximize_toggle_btn"),
        Sense::click(),
    );
    if max_btn_resp.clicked() {
        state.is_maximized = !state.is_maximized;
        if !state.is_maximized
            && !state.show_arrangement_view
            && !state.show_inspector
            && !state.show_phoneme_ruler
        {
            state.show_arrangement_view = true;
            state.show_inspector = true;
            state.show_phoneme_ruler = true;
        }
        ui.ctx().request_repaint();
    }

    let scrub_ruler_rect = Rect::from_min_max(
        ruler_rect.min,
        Pos2::new(
            (ruler_rect.max.x - 32.0).max(ruler_rect.min.x),
            ruler_rect.max.y,
        ),
    );

    let ruler_response = ui.interact(
        scrub_ruler_rect,
        ui.make_persistent_id("piano_roll_ruler_interaction"),
        Sense::click_and_drag(),
    );

    let is_hovered = max_btn_resp.hovered();
    let (btn_bg, btn_stroke, text_color, icon_symbol) = if state.is_maximized {
        (
            if is_hovered {
                theme.c32_alpha(theme.accent_color, 0.28)
            } else {
                theme.c32_alpha(theme.bg_canvas, 0.82)
            },
            Stroke::new(1.0_f32, theme.accent_c32()),
            theme.accent_c32(),
            "[v]",
        )
    } else {
        (
            if is_hovered {
                theme.c32_alpha(theme.accent_color, 0.22)
            } else {
                theme.c32_alpha(theme.bg_canvas, 0.82)
            },
            Stroke::new(
                1.0_f32,
                if is_hovered {
                    theme.accent_c32()
                } else {
                    theme.accent_soft_c32()
                },
            ),
            if is_hovered {
                theme.accent_c32()
            } else {
                theme.accent_soft_c32()
            },
            "[^]",
        )
    };

    ruler_painter.rect_filled(max_btn_rect, theme.ui_rounding(), btn_bg);
    ruler_painter.rect_stroke(max_btn_rect, theme.ui_rounding(), btn_stroke);
    ruler_painter.text(
        max_btn_rect.center(),
        egui::Align2::CENTER_CENTER,
        icon_symbol,
        egui::FontId::proportional(12.0),
        text_color,
    );

    if is_hovered {
        max_btn_resp.clone().on_hover_text(if state.is_maximized {
            lang.tr(
                "Restaurar layout padrão (F11 / Shift+F)",
                "Restore default layout (F11 / Shift+F)",
            )
        } else {
            lang.tr(
                "Maximizar Piano Roll / Otimizar espaço (F11 / Shift+F)",
                "Maximize Piano Roll / Optimize space (F11 / Shift+F)",
            )
        });
    }

    let mouse_hover = ui.input(|i| i.pointer.hover_pos());
    let mouse_primary_pressed = ui.input(|i| i.pointer.primary_pressed());
    let mouse_primary_down = ui.input(|i| i.pointer.primary_down());

    if let Some(mpos) = mouse_hover {
        if ruler_rect.contains(mpos) {
            if let Some(in_rect) = loop_in_pin_rect {
                if in_rect.contains(mpos) {
                    ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::ResizeHorizontal);
                    if mouse_primary_pressed {
                        state.dragging_loop_pin_in = true;
                    }
                }
            }
            if let Some(out_rect) = loop_out_pin_rect {
                if out_rect.contains(mpos) {
                    ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::ResizeHorizontal);
                    if mouse_primary_pressed {
                        state.dragging_loop_pin_out = true;
                    }
                }
            }
            if !state.dragging_loop_pin_in && !state.dragging_loop_pin_out {
                if let Some(win_rect) = loop_window_rect {
                    if win_rect.contains(mpos) && mpos.y <= ruler_rect.min.y + 7.0 {
                        ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Grab);
                        if mouse_primary_pressed {
                            state.dragging_loop_window = true;
                            state.loop_window_drag_start_x = Some(mpos.x);
                            state.loop_drag_initial_start_ms = state.loop_start_ms;
                            state.loop_drag_initial_end_ms = state.loop_end_ms;
                        }
                    }
                }
            }
        }
    }

    if mouse_primary_down {
        if let Some(mpos) = ui.input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()))
        {
            let raw_t = (mpos.x - (ruler_rect.min.x + keyboard_width) + timeline_scroll_x) as f64
                / state.px_per_ms as f64;
            let scrubbed_t =
                apply_snap_with_zoom(raw_t.max(0.0), snap_option, bpm, state.px_per_ms);

            if state.dragging_loop_pin_in {
                state.loop_start_ms = scrubbed_t.min(state.loop_end_ms - 20.0).max(0.0);
                state.loop_enabled = true;
                ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::ResizeHorizontal);
            } else if state.dragging_loop_pin_out {
                state.loop_end_ms = scrubbed_t.max(state.loop_start_ms + 20.0);
                state.loop_enabled = true;
                ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::ResizeHorizontal);
            } else if state.dragging_loop_window {
                if let Some(start_x) = state.loop_window_drag_start_x {
                    let delta_px = mpos.x - start_x;
                    let delta_ms = delta_px as f64 / state.px_per_ms as f64;
                    let loop_len =
                        state.loop_drag_initial_end_ms - state.loop_drag_initial_start_ms;
                    let new_start = (state.loop_drag_initial_start_ms + delta_ms).max(0.0);
                    state.loop_start_ms =
                        apply_snap_with_zoom(new_start, snap_option, bpm, state.px_per_ms);
                    state.loop_end_ms = state.loop_start_ms + loop_len;
                    state.loop_enabled = true;
                    ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::Grabbing);
                }
            }
        }
    } else {
        state.dragging_loop_pin_in = false;
        state.dragging_loop_pin_out = false;
        state.dragging_loop_window = false;
        state.loop_window_drag_start_x = None;
    }

    let is_dragging_loop =
        state.dragging_loop_pin_in || state.dragging_loop_pin_out || state.dragging_loop_window;

    if !is_dragging_loop
        && !jumped_to_marker
        && (ruler_response.clicked() || ruler_response.dragged())
    {
        if let Some(mpos) = ruler_response.interact_pointer_pos() {
            let shift_held = ui.input(|i| i.modifiers.shift);
            let raw_t = (mpos.x - (ruler_rect.min.x + keyboard_width) + timeline_scroll_x) as f64
                / state.px_per_ms as f64;
            let scrubbed_t =
                apply_snap_with_zoom(raw_t.max(0.0), snap_option, bpm, state.px_per_ms);

            if shift_held {
                // Shift+Click/Drag sets loop boundary
                if ruler_response.clicked() {
                    state.loop_start_ms = scrubbed_t;
                    state.loop_end_ms = scrubbed_t + (60000.0 / bpm) * 4.0;
                    state.loop_enabled = true;
                } else if ruler_response.dragged() {
                    if scrubbed_t > state.loop_start_ms {
                        state.loop_end_ms = scrubbed_t;
                    } else {
                        state.loop_start_ms = scrubbed_t;
                    }
                    state.loop_enabled = true;
                }
            } else {
                state.is_scrubbing_ruler = true;
                state.playhead_ms = scrubbed_t;
                on_playhead_scrubbed(scrubbed_t);

                let playhead_canvas_x = (scrubbed_t * state.px_per_ms as f64) as f32;
                let visible_w = (ui.available_width() - keyboard_width).max(100.0);
                if playhead_canvas_x < state.horizontal_scroll_offset + 50.0 {
                    state.horizontal_scroll_offset = (playhead_canvas_x - 50.0).max(0.0);
                } else if playhead_canvas_x > state.horizontal_scroll_offset + visible_w - 70.0 {
                    state.horizontal_scroll_offset =
                        (playhead_canvas_x - visible_w + 70.0).max(0.0);
                }
            }
        }
    }

    if state.is_scrubbing_ruler && !ui.input(|i| i.pointer.primary_down()) {
        state.is_scrubbing_ruler = false;
    }

    ruler_rect
}
