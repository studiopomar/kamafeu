use crate::gui::piano_roll::PianoRollState;
use crate::gui::theme::ThemeConfig;
use crate::oto::Voicebank;
use crate::project::model::{UNote, UPhonemeOverride};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};

fn finite_or_zero(value: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

pub fn default_consonant_ms_for_lyric(lyric: &str, duration_ms: f64) -> f64 {
    let trimmed = lyric.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("r")
        || trimmed == "+"
        || trimmed.starts_with("+ ")
        || trimmed == "-"
    {
        return 0.0;
    }
    (duration_ms.max(20.0) * 0.22).clamp(18.0, 85.0)
}

pub fn resolved_consonant_timing_ms(note: &UNote, oto_consonant_ms: f64) -> (f64, f64) {
    let base_raw = if oto_consonant_ms.is_finite() && oto_consonant_ms > 0.0 {
        oto_consonant_ms
    } else {
        default_consonant_ms_for_lyric(&note.lyric, note.duration_ms)
    };
    if base_raw <= 0.0 {
        return (0.0, 0.0);
    }
    let scale =
        crate::phonemizer::consonant_velocity_time_scale(note.expressions.consonant_velocity);
    let base_ms = base_raw * scale;
    let offset_ms = finite_or_zero(note.expressions.consonant_timing_offset_ms);
    let max_ms = (note.duration_ms.max(20.0) * 0.92).max(10.0);
    let min_ms = 5.0_f64.min(max_ms);
    // Negative offsets lengthen the consonant and delay the vowel; positive
    // offsets shorten the consonant and bring the vowel in sooner.
    let active_ms = (base_ms - offset_ms).clamp(min_ms, max_ms);
    (base_ms, active_ms)
}

pub fn apply_consonant_timing_drag(
    note: &mut UNote,
    oto_consonant_ms: f64,
    initial_offset_ms: f64,
    delta_ms: f64,
) -> f64 {
    let (base_ms, _) = resolved_consonant_timing_ms(note, oto_consonant_ms);
    if base_ms <= 0.0 {
        return 0.0;
    }
    let max_ms = (note.duration_ms.max(20.0) * 0.92).max(10.0);
    let min_ms = 5.0_f64.min(max_ms);
    let min_offset = (base_ms - max_ms).min(0.0);
    let max_offset = (base_ms - min_ms).max(0.0);
    let new_offset = (initial_offset_ms + delta_ms)
        .clamp(min_offset, max_offset)
        .clamp(-500.0, 500.0);
    note.expressions.consonant_timing_offset_ms = new_offset;
    base_ms - new_offset
}

fn cached_subphonemes(
    cached: &[crate::gui::piano_roll::state::CachedPhoneme],
) -> Vec<(String, f64, f64)> {
    cached
        .iter()
        .map(|phone| {
            let position = finite_or_zero(phone.relative_position_ms);
            let duration = finite_or_zero(phone.duration_ms).max(0.0);
            (phone.alias.clone(), position, duration)
        })
        .collect()
}

fn explicit_phoneme_parts(lyric: &str) -> Vec<&str> {
    lyric
        .trim()
        .split(['.', ';', ',', '|', '/'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

fn apply_phoneme_alias_edit(note: &mut UNote, index: usize, alias: &str, cached_count: usize) {
    let separator = ['.', ';', ',', '|', '/']
        .into_iter()
        .find(|separator| note.lyric.contains(*separator));
    if let Some(separator) = separator {
        let mut parts: Vec<String> = note
            .lyric
            .split(separator)
            .map(|part| part.trim().to_owned())
            .collect();
        if index < parts.len() {
            parts[index] = alias.to_owned();
            note.lyric = parts.join(&separator.to_string());
            return;
        }
    }

    if cached_count > 0 && index < cached_count {
        if let Some(item) = note
            .phoneme_overrides
            .iter_mut()
            .find(|item| item.index == index)
        {
            item.phoneme = Some(alias.to_owned());
        } else {
            note.phoneme_overrides.push(UPhonemeOverride {
                index,
                phoneme: Some(alias.to_owned()),
                ..UPhonemeOverride::default()
            });
        }
    } else {
        note.lyric = alias.to_owned();
    }
}

pub fn draw_phoneme_ruler(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    state: &mut PianoRollState,
    notes: &mut crate::project::SharedVec<UNote>,
    voicebank: Option<&Voicebank>,
    is_diffsinger: bool,
    _ruler_rect: Rect,
    keyboard_width: f32,
    timeline_scroll_x: f32,
    bpm: f64,
    on_before_change: &mut dyn FnMut(),
    on_note_changed: &mut dyn FnMut(),
) {
    if !state.show_phoneme_ruler || state.is_maximized {
        return;
    }

    let ruler_h = 68.0f32;

    egui::TopBottomPanel::bottom("bottom_phoneme_envelope_ruler")
        .resizable(false)
        .exact_height(ruler_h)
        .frame(egui::Frame::none().fill(theme.bg_panel_c32()))
        .show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(keyboard_width);

                let was_editing_phoneme = state.editing_phoneme_index.is_some();
                let mut commit_phoneme_edit: Option<(usize, usize, String)> = None;

                let available_w = (ui.available_width() - 4.0).max(100.0);
                let (strip_rect, _strip_response) = ui.allocate_exact_size(
                    Vec2::new(available_w, ruler_h - 2.0),
                    Sense::click_and_drag(),
                );

                let painter = ui.painter_at(strip_rect);
                painter.rect_filled(strip_rect, Rounding::ZERO, theme.bg_canvas_c32());
                painter.line_segment(
                    [
                        Pos2::new(strip_rect.min.x, strip_rect.min.y),
                        Pos2::new(strip_rect.max.x, strip_rect.min.y),
                    ],
                    Stroke::new(1.0_f32, theme.grid_line_bar_c32()),
                );

                let is_primary_down = ui.input(|i| i.pointer.primary_down());
                let is_secondary_down = ui.input(|i| i.pointer.secondary_down());
                let drag_active = state.dragging_diffsinger_phone_onset.is_some()
                    || state.dragging_phoneme_handle.is_some()
                    || state.dragging_subphoneme_boundary.is_some()
                    || state.dragging_envelope_pt.is_some()
                    || state.dragging_phoneme_envelope_pt.is_some();
                let pointer_pos = ui.input(|i| {
                    let pos = i.pointer.latest_pos()?;
                    let started_in_ruler = i
                        .pointer
                        .press_origin()
                        .is_some_and(|origin| strip_rect.contains(origin));

                    // A captured drag may leave the strip for edge scrolling, but
                    // pointer coordinates from another panel must not mutate the
                    // ruler unless the gesture really started here.
                    (strip_rect.contains(pos)
                        || (drag_active && is_primary_down && started_in_ruler))
                        .then_some(pos)
                });

                if is_primary_down
                    && (state.dragging_phoneme_handle.is_some()
                        || state.dragging_subphoneme_boundary.is_some()
                        || state.dragging_diffsinger_phone_onset.is_some()
                        || state.dragging_envelope_pt.is_some()
                        || state.dragging_phoneme_envelope_pt.is_some())
                {
                    if let Some(pos) = pointer_pos {
                        let edge_margin = 40.0f32;
                        let left_edge = strip_rect.min.x + edge_margin;
                        let right_edge = strip_rect.max.x - edge_margin;
                        let mut scroll_delta = 0.0f32;

                        if pos.x > right_edge {
                            let dist = (pos.x - right_edge).max(0.0);
                            scroll_delta = (dist / edge_margin).clamp(0.2, 4.0) * 16.0;
                        } else if pos.x < left_edge {
                            let dist = (left_edge - pos.x).max(0.0);
                            scroll_delta = -(dist / edge_margin).clamp(0.2, 4.0) * 16.0;
                        }

                        if scroll_delta != 0.0 {
                            state.horizontal_scroll_offset =
                                (state.horizontal_scroll_offset + scroll_delta).max(0.0);
                            state.is_edge_autoscrolling = true;
                            ui.ctx().request_repaint();
                        }
                    }
                }

                if !is_primary_down {
                    state.is_edge_autoscrolling = false;
                    if state
                        .dragging_phoneme_handle
                        .is_some_and(|(_, kind, _, _)| kind == 2)
                    {
                        state.phoneme_cache_hash = 0;
                    }
                    if state.dragging_phoneme_handle.is_some()
                        || state.dragging_subphoneme_boundary.is_some()
                        || state.dragging_diffsinger_phone_onset.is_some()
                        || state.dragging_envelope_pt.is_some()
                        || state.dragging_phoneme_envelope_pt.is_some()
                    {
                        state.dragging_phoneme_handle = None;
                        state.dragging_subphoneme_boundary = None;
                        state.dragging_diffsinger_phone_onset = None;
                        state.dragging_envelope_pt = None;
                        state.dragging_phoneme_envelope_pt = None;
                        state.continuous_edit_dirty = true;
                        on_note_changed();
                    }
                }

                if is_secondary_down && !state.right_click_reset_active {
                    state.right_click_reset_active = true;
                    on_before_change();
                } else if !is_secondary_down && state.right_click_reset_active {
                    state.right_click_reset_active = false;
                    state.continuous_edit_dirty = true;
                    on_note_changed();
                }

                // Zoom can briefly be zero/non-finite while the canvas is
                // being resized or a trackpad gesture is committed. Keep the
                // ruler interactive without allowing invalid screen geometry
                // to leak into note handles or bar positions.
                let px_per_ms = f64::from(state.px_per_ms).max(0.001).min(100.0);

                let safe_bpm = if bpm.is_finite() {
                    bpm.clamp(1.0, 1_000.0)
                } else {
                    120.0
                };
                let beat_ms = 60000.0 / safe_bpm;
                let bar_ms = beat_ms * 4.0;
                let start_time_ms = (timeline_scroll_x as f64 / px_per_ms).max(0.0);
                let end_time_ms = ((timeline_scroll_x + available_w) as f64 / px_per_ms).max(0.0);
                let first_bar = (start_time_ms / bar_ms).floor() as i64;
                let last_bar = (end_time_ms / bar_ms).ceil() as i64;

                for bar in first_bar..=last_bar {
                    let bar_time = bar as f64 * bar_ms;
                    let x = crate::gui::piano_roll::state::timeline_time_to_screen_x(
                        strip_rect.min.x,
                        bar_time,
                        state.px_per_ms,
                        timeline_scroll_x,
                    );
                    if x >= strip_rect.min.x && x <= strip_rect.max.x {
                        painter.line_segment(
                            [
                                Pos2::new(x, strip_rect.min.y),
                                Pos2::new(x, strip_rect.max.y),
                            ],
                            Stroke::new(
                                1.0_f32,
                                ui.visuals().hyperlink_color.linear_multiply(140.0 / 255.0),
                            ),
                        );
                        painter.text(
                            Pos2::new(x + 4.0, strip_rect.max.y - 4.0),
                            egui::Align2::LEFT_BOTTOM,
                            format!("{}", bar + 1),
                            egui::FontId::proportional(9.0),
                            theme.text_muted_c32(),
                        );
                    }
                }

                // OpenUtau's phoneme canvas is intentionally compact: the
                // envelope occupies the center band while labels and timing
                // markers remain readable above/below it.
                let y_top = strip_rect.min.y + 22.0;
                let y_bottom = strip_rect.max.y - 9.0;

                // Envelope scale: 0%, 100% and 200% are visible at a glance.
                // This also makes the visual editor agree with the UTAU level
                // range used by the model and by OpenUtau.
                let envelope_height = (y_bottom - y_top).max(1.0);
                for (level, color, width) in [
                    (
                        0.0_f32,
                        theme.text_muted_c32().linear_multiply(0.40),
                        1.0_f32,
                    ),
                    (
                        0.5_f32,
                        theme.text_muted_c32().linear_multiply(0.45),
                        1.0_f32,
                    ),
                    (
                        1.0_f32,
                        ui.visuals().hyperlink_color.linear_multiply(125.0 / 255.0),
                        1.2_f32,
                    ),
                ] {
                    let y = y_bottom - envelope_height * level;
                    painter.line_segment(
                        [
                            Pos2::new(strip_rect.min.x, y),
                            Pos2::new(strip_rect.max.x, y),
                        ],
                        Stroke::new(width, color),
                    );
                }
                painter.text(
                    Pos2::new(strip_rect.min.x + 4.0, y_top - 3.0),
                    egui::Align2::LEFT_BOTTOM,
                    "200%",
                    egui::FontId::proportional(8.0),
                    theme.text_muted_c32(),
                );
                painter.text(
                    Pos2::new(strip_rect.min.x + 4.0, y_bottom - envelope_height * 0.5),
                    egui::Align2::LEFT_CENTER,
                    "100%",
                    egui::FontId::proportional(8.0),
                    theme.text_muted_c32(),
                );

                let mut previous_note_end_ms: Option<f64> = None;
                let mut previous_note_lyric: Option<String> = None;
                // OpenUtau's P4 edits the overlap of `phoneme.Next`, which
                // can be the first phoneme of the next adjacent note.
                let phoneme_successors = {
                    let mut ordered = Vec::<(usize, usize, f64, f64)>::new();
                    for (cached_note_index, cached_phones) in
                        state.note_phonemes_cache.iter().enumerate()
                    {
                        let note_start = notes
                            .get(cached_note_index)
                            .map(|note| note.position_ms)
                            .unwrap_or(0.0);
                        for (cached_phoneme_index, phone) in cached_phones.iter().enumerate() {
                            let start = note_start + phone.relative_position_ms;
                            ordered.push((
                                cached_note_index,
                                cached_phoneme_index,
                                start,
                                start + phone.duration_ms.max(0.0),
                            ));
                        }
                    }
                    ordered.sort_by(|left, right| left.2.total_cmp(&right.2));
                    let mut successors = std::collections::HashMap::new();
                    for pair in ordered.windows(2) {
                        if (pair[1].2 - pair[0].3).abs() <= 0.001 {
                            successors.insert((pair[0].0, pair[0].1), (pair[1].0, pair[1].1));
                        }
                    }
                    successors
                };

                let mut pending_note_edits: Vec<(usize, Box<dyn FnOnce(&mut UNote)>)> = Vec::new();
                for (note_index, note) in notes.iter().enumerate() {
                    let note_position_ms = if note.position_ms.is_finite() {
                        note.position_ms
                    } else {
                        0.0
                    };
                    let note_duration_ms = if note.duration_ms.is_finite() {
                        note.duration_ms.max(0.0)
                    } else {
                        0.0
                    };
                    let prior_end_ms = previous_note_end_ms;
                    let prior_lyric = previous_note_lyric.clone();
                    previous_note_end_ms = Some(note_position_ms + note_duration_ms);
                    previous_note_lyric = Some(note.lyric.clone());

                    let x_start = crate::gui::piano_roll::state::timeline_time_to_screen_x(
                        strip_rect.min.x,
                        note_position_ms,
                        state.px_per_ms,
                        timeline_scroll_x,
                    );
                    let x_end = crate::gui::piano_roll::state::timeline_time_to_screen_x(
                        strip_rect.min.x,
                        note_position_ms + note_duration_ms,
                        state.px_per_ms,
                        timeline_scroll_x,
                    );

                    if x_end < strip_rect.min.x - 300.0 || x_start > strip_rect.max.x + 300.0 {
                        continue;
                    }

                    let is_selected = state.selected_note_index == Some(note_index)
                        || state.selected_note_indices.contains(&note_index);

                    let lyric_trimmed = note.lyric.trim().to_string();
                    let is_plus = lyric_trimmed == "+" || lyric_trimmed.starts_with("+ ");

                    let subphonemes: Vec<(String, f64, f64)> =
                        if let Some(cached) = state.note_phonemes_cache.get(note_index) {
                            if !cached.is_empty() {
                                cached_subphonemes(cached)
                            } else {
                                let manual_parts = explicit_phoneme_parts(&lyric_trimmed);
                                if manual_parts.len() > 1 {
                                    let durs = note.resolved_phoneme_durations(manual_parts.len());
                                    let mut cur_pos = 0.0;
                                    manual_parts
                                        .into_iter()
                                        .zip(durs)
                                        .map(|(s, d)| {
                                            let p = cur_pos;
                                            cur_pos += d;
                                            (s.to_string(), p, d)
                                        })
                                        .collect()
                                } else {
                                    vec![(lyric_trimmed.clone(), 0.0, note_duration_ms)]
                                }
                            }
                        } else {
                            let manual_parts = explicit_phoneme_parts(&lyric_trimmed);
                            if manual_parts.len() > 1 {
                                let durs = note.resolved_phoneme_durations(manual_parts.len());
                                let mut cur_pos = 0.0;
                                manual_parts
                                    .into_iter()
                                    .zip(durs)
                                    .map(|(s, d)| {
                                        let p = cur_pos;
                                        cur_pos += d;
                                        (s.to_string(), p, d)
                                    })
                                    .collect()
                            } else {
                                vec![(lyric_trimmed.clone(), 0.0, note_duration_ms)]
                            }
                        };
                    let can_edit_manual_split = explicit_phoneme_parts(&lyric_trimmed).len() > 1;

                    let oto_consonant = finite_or_zero(
                        state
                            .oto_consonant_cache
                            .get(note_index)
                            .copied()
                            .unwrap_or(0.0),
                    );
                    let oto_preutter = finite_or_zero(
                        state
                            .oto_preutter_cache
                            .get(note_index)
                            .copied()
                            .unwrap_or(0.0),
                    );
                    let oto_overlap = finite_or_zero(
                        state
                            .oto_overlap_cache
                            .get(note_index)
                            .copied()
                            .unwrap_or(0.0),
                    );

                    let consonant_v_scale = crate::phonemizer::consonant_velocity_time_scale(
                        note.expressions.consonant_velocity,
                    );

                    let (base_consonant_ms, active_consonant_ms) =
                        resolved_consonant_timing_ms(note, oto_consonant);

                    let base_preutter_ms = oto_preutter * consonant_v_scale;
                    let active_preutter_ms = (base_preutter_ms
                        + finite_or_zero(note.expressions.preutter_offset_ms))
                    .max(0.0);

                    let base_overlap_ms = oto_overlap * consonant_v_scale;
                    let active_overlap_ms =
                        base_overlap_ms + finite_or_zero(note.expressions.overlap_offset_ms);

                    let preutter_x = x_start - (active_preutter_ms * px_per_ms) as f32;
                    let overlap_x = x_start
                        - ((active_preutter_ms - active_overlap_ms).max(0.0) * px_per_ms) as f32;
                    let consonant_x =
                        (x_start + (active_consonant_ms * px_per_ms) as f32).clamp(x_start, x_end);

                    if state.right_click_reset_active {
                        if let Some(pos) = pointer_pos {
                            let first_sub_x = subphonemes
                                .first()
                                .map(|s| x_start + (s.1 * px_per_ms) as f32)
                                .unwrap_or(x_start);
                            let min_x = preutter_x.min(x_start).min(first_sub_x) - 10.0;
                            let touch_rect = Rect::from_min_max(
                                Pos2::new(min_x, strip_rect.min.y),
                                Pos2::new(x_end + 10.0, strip_rect.max.y),
                            );
                            if touch_rect.contains(pos) {
                                if note.expressions.consonant_timing_offset_ms != 0.0
                                    || note.expressions.preutter_offset_ms != 0.0
                                    || note.expressions.overlap_offset_ms != 0.0
                                {
                                    pending_note_edits.push((
                                        note_index,
                                        Box::new(|note| {
                                            note.expressions.consonant_timing_offset_ms = 0.0;
                                            note.expressions.preutter_offset_ms = 0.0;
                                            note.expressions.overlap_offset_ms = 0.0;
                                        }),
                                    ));
                                    state.continuous_edit_dirty = true;
                                }
                                if !note.phoneme_durations_ms.is_empty() {
                                    pending_note_edits.push((
                                        note_index,
                                        Box::new(|note| {
                                            note.phoneme_durations_ms.clear();
                                        }),
                                    ));
                                    state.phoneme_cache_hash = 0;
                                    state.continuous_edit_dirty = true;
                                }
                            }
                        }
                    }

                    let has_previous_adjacent =
                        prior_end_ms.is_some_and(|prev_end| prev_end >= note_position_ms - 2.0);
                    // OpenUtau's phoneme canvas uses a stable blue envelope
                    // fill; selection changes brightness, not the identity of
                    // the control surface.
                    let fill_color = if is_selected {
                        // Keep the theme hue, but prevent a bright custom
                        // note color from turning the selected surface into
                        // an unreadable cyan/white block.
                        theme.note_selected_fill_c32().linear_multiply(0.34)
                    } else {
                        theme.c32_alpha(theme.note_fill, 0.34)
                    };
                    let stroke_color = if is_selected {
                        theme.note_selected_fill_c32().linear_multiply(0.72)
                    } else {
                        theme.c32_alpha(theme.note_stroke, 0.62)
                    };

                    let attack_end_x = overlap_x.max(preutter_x);

                    // The legacy aggregate note envelope and its auxiliary
                    // handles are intentionally not painted here. OpenUtau's
                    // phoneme canvas paints one P1-P5 envelope per phoneme.
                    // Keep the old interaction code below for compatibility,
                    // but keep it out of the visual lane.
                    if false {
                        // OpenUtau/UTAU uses one continuous five-point envelope
                        // per note. Phoneme timing below is only geometry and
                        // must never create a second envelope curve.
                        let envelope_points = note.envelope.get_effective_points(note_duration_ms);
                        let env_pts: Vec<Pos2> = envelope_points
                            .iter()
                            .map(|(time, level)| {
                                Pos2::new(
                                    x_start + (*time * px_per_ms) as f32,
                                    y_bottom
                                        - (level.clamp(0.0, 200.0) as f32 / 100.0)
                                            * (y_bottom - y_top)
                                            * 0.5,
                                )
                            })
                            .collect();

                        let start_base_x = preutter_x.min(env_pts[0].x);
                        let end_base_x = x_end.max(env_pts[4].x);

                        let poly_points = vec![
                            Pos2::new(start_base_x, y_bottom),
                            env_pts[0],
                            env_pts[1],
                            env_pts[2],
                            env_pts[3],
                            env_pts[4],
                            Pos2::new(end_base_x, y_bottom),
                        ];

                        painter.add(egui::Shape::convex_polygon(
                            poly_points,
                            fill_color,
                            Stroke::NONE,
                        ));

                        painter.line_segment(
                            [Pos2::new(start_base_x, y_bottom), env_pts[0]],
                            Stroke::new(if is_selected { 1.6_f32 } else { 1.0_f32 }, stroke_color),
                        );
                        for pair in env_pts.windows(2) {
                            painter.line_segment(
                                [pair[0], pair[1]],
                                Stroke::new(
                                    if is_selected { 1.6_f32 } else { 1.0_f32 },
                                    stroke_color,
                                ),
                            );
                        }
                        painter.line_segment(
                            [env_pts[4], Pos2::new(end_base_x, y_bottom)],
                            Stroke::new(if is_selected { 1.6_f32 } else { 1.0_f32 }, stroke_color),
                        );

                        if !is_plus && consonant_x > x_start + 1.0 && consonant_x < x_end {
                            let c_rect = Rect::from_min_max(
                                Pos2::new(attack_end_x.max(x_start), y_top),
                                Pos2::new(consonant_x, y_bottom),
                            );
                            if c_rect.width() > 1.0 {
                                painter.rect_filled(
                                    c_rect,
                                    Rounding::ZERO,
                                    ui.visuals().hyperlink_color.linear_multiply(45.0 / 255.0),
                                );
                            }
                            painter.line_segment(
                                [
                                    Pos2::new(consonant_x, y_top),
                                    Pos2::new(consonant_x, y_bottom),
                                ],
                                Stroke::new(
                                    1.2_f32,
                                    ui.visuals().hyperlink_color.linear_multiply(200.0 / 255.0),
                                ),
                            );
                        }

                        if !is_plus
                            && has_previous_adjacent
                            && active_overlap_ms > 0.0
                            && overlap_x > preutter_x + 0.5
                        {
                            painter.line_segment(
                                [Pos2::new(preutter_x, y_top), Pos2::new(overlap_x, y_bottom)],
                                Stroke::new(
                                    if is_selected { 1.8_f32 } else { 1.2_f32 },
                                    stroke_color,
                                ),
                            );
                            painter.line_segment(
                                [Pos2::new(preutter_x, y_bottom), Pos2::new(overlap_x, y_top)],
                                Stroke::new(
                                    if is_selected { 1.8_f32 } else { 1.2_f32 },
                                    stroke_color,
                                ),
                            );
                            let circle_radius = 3.2f32;
                            painter.circle(
                                Pos2::new(preutter_x, y_top),
                                circle_radius,
                                ui.visuals().panel_fill,
                                Stroke::new(1.3_f32, stroke_color),
                            );
                            painter.circle(
                                Pos2::new(overlap_x, y_bottom),
                                circle_radius,
                                ui.visuals().panel_fill,
                                Stroke::new(1.3_f32, stroke_color),
                            );
                        }

                        let circle_radius = 4.0f32;
                        let mut draw_anchor_handle =
                            |pos: Pos2, kind: u8, color: Color32, tooltip: &str| {
                                if pos.x >= strip_rect.min.x - 10.0
                                    && pos.x <= strip_rect.max.x + 10.0
                                {
                                    let clamped_x = pos.x.clamp(strip_rect.min.x, strip_rect.max.x);
                                    let draw_pos = Pos2::new(clamped_x, pos.y);
                                    let is_dragging_this = state
                                        .dragging_phoneme_handle
                                        .is_some_and(|(d_note, d_kind, _, _)| {
                                            d_note == note_index && d_kind == kind
                                        });
                                    let mut is_hover = false;
                                    if let Some(cursor_pos) = pointer_pos {
                                        // The consonant boundary is a timing control, so
                                        // make its whole vertical guide easy to grab. The
                                        // other anchors remain small point handles.
                                        is_hover = (cursor_pos.x - clamped_x).abs()
                                            <= if kind == 2 { 8.0 } else { 10.0 }
                                            && if kind == 2 {
                                                cursor_pos.y >= y_top - 2.0
                                                    && cursor_pos.y <= y_bottom + 2.0
                                            } else {
                                                (cursor_pos.y - pos.y).abs() <= 10.0
                                            };
                                    }
                                    let active = is_hover || is_dragging_this;
                                    let node_stroke_color = if active {
                                        theme.note_stroke_c32()
                                    } else {
                                        color
                                    };
                                    let node_fill = if active {
                                        color
                                    } else {
                                        ui.visuals().panel_fill
                                    };
                                    painter.circle(
                                        draw_pos,
                                        if active {
                                            circle_radius + 1.8
                                        } else {
                                            circle_radius
                                        },
                                        node_fill,
                                        Stroke::new(
                                            if active { 2.0_f32 } else { 1.3_f32 },
                                            node_stroke_color,
                                        ),
                                    );
                                    if active {
                                        ui.ctx()
                                            .set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                        let text_shape = painter.layout_no_wrap(
                                            tooltip.to_string(),
                                            egui::FontId::proportional(10.0),
                                            theme.text_primary_c32(),
                                        );
                                        let pill_rect = Rect::from_center_size(
                                            Pos2::new(clamped_x, strip_rect.min.y + 10.0),
                                            Vec2::new(text_shape.size().x + 12.0, 16.0),
                                        );
                                        painter.rect_filled(
                                            pill_rect,
                                            Rounding::same(4.0),
                                            ui.visuals().panel_fill.linear_multiply(230.0 / 255.0),
                                        );
                                        painter.rect_stroke(
                                            pill_rect,
                                            Rounding::same(4.0),
                                            Stroke::new(1.0_f32, color),
                                        );
                                        painter.galley(
                                            Pos2::new(
                                                pill_rect.center().x - text_shape.size().x * 0.5,
                                                pill_rect.center().y - text_shape.size().y * 0.5,
                                            ),
                                            text_shape,
                                            theme.text_primary_c32(),
                                        );
                                        if is_primary_down
                                            && state.dragging_phoneme_handle.is_none()
                                            && state.dragging_subphoneme_boundary.is_none()
                                        {
                                            on_before_change();
                                            let init_val = match kind {
                                                0 => note.expressions.preutter_offset_ms,
                                                1 => note.expressions.overlap_offset_ms,
                                                2 => note.expressions.consonant_timing_offset_ms,
                                                3 => note.position_ms,
                                                4 => note.envelope.p5,
                                                5 => note.duration_ms,
                                                _ => 0.0,
                                            };
                                            let init_timeline_x =
                                                if let Some(cursor_pos) = pointer_pos {
                                                    cursor_pos.x + timeline_scroll_x
                                                } else {
                                                    draw_pos.x + timeline_scroll_x
                                                };
                                            state.dragging_phoneme_handle =
                                                Some((note_index, kind, init_timeline_x, init_val));
                                            state.selected_note_index = Some(note_index);
                                        }
                                    }
                                }
                            };

                        // 1. Ponto de Preutter (Início de Emissão / Ataque)
                        draw_anchor_handle(
                            Pos2::new(preutter_x, y_bottom),
                            0,
                            theme.note_stroke_c32(),
                            &format!(
                                "Preutter: {:.1}ms ({:+.0}ms)",
                                active_preutter_ms, note.expressions.preutter_offset_ms
                            ),
                        );

                        // 2. Ponto de Overlap (Início da Vogal / Crossfade)
                        draw_anchor_handle(
                            Pos2::new(overlap_x, y_top),
                            1,
                            theme.accent_c32(),
                            &format!(
                                "Overlap: {:.1}ms ({:+.0}ms)",
                                active_overlap_ms, note.expressions.overlap_offset_ms
                            ),
                        );

                        // 4. Ponto de Início da Nota (Onset)
                        if (preutter_x - x_start).abs() > 4.0 {
                            draw_anchor_handle(
                                Pos2::new(x_start, y_top),
                                3,
                                theme.note_stroke_c32(),
                                &format!("Início da Nota: {:.0}ms", note.position_ms),
                            );
                        }

                        // Draggable Envelope Handles on the Ruler when active/selected
                        if state.show_envelope_handles || is_selected {
                            let env_labels = [
                                format!(
                                    "P1: {:.1}ms | {:.0}%",
                                    envelope_points[0].0, envelope_points[0].1
                                ),
                                format!(
                                    "P2: {:.1}ms | {:.0}%",
                                    envelope_points[1].0, envelope_points[1].1
                                ),
                                format!(
                                    "P3: {:.1}ms | {:.0}%",
                                    envelope_points[2].0, envelope_points[2].1
                                ),
                                format!(
                                    "P4: {:.1}ms | {:.0}%",
                                    envelope_points[3].0, envelope_points[3].1
                                ),
                                format!(
                                    "P5: {:.1}ms | {:.0}%",
                                    envelope_points[4].0, envelope_points[4].1
                                ),
                            ];

                            for (pt_i, (pos, tooltip)) in
                                env_pts.iter().zip(env_labels.iter()).enumerate()
                            {
                                if pos.x >= strip_rect.min.x - 10.0
                                    && pos.x <= strip_rect.max.x + 10.0
                                {
                                    let clamped_x = pos.x.clamp(strip_rect.min.x, strip_rect.max.x);
                                    let draw_pos = Pos2::new(clamped_x, pos.y);
                                    let is_dragging_this =
                                        state.dragging_envelope_pt == Some((note_index, pt_i));
                                    let mut is_hover = false;
                                    if let Some(cursor_pos) = pointer_pos {
                                        is_hover = (cursor_pos.x - clamped_x).abs() <= 10.0
                                            && (cursor_pos.y - pos.y).abs() <= 10.0;
                                    }
                                    let active = is_hover || is_dragging_this;
                                    let color = theme.note_stroke_c32();
                                    let node_stroke_color = if active {
                                        theme.note_hover_c32()
                                    } else {
                                        color
                                    };
                                    let node_fill = if active {
                                        color
                                    } else {
                                        ui.visuals().panel_fill
                                    };
                                    painter.circle(
                                        draw_pos,
                                        if active {
                                            circle_radius + 1.8
                                        } else {
                                            circle_radius
                                        },
                                        node_fill,
                                        Stroke::new(
                                            if active { 2.0_f32 } else { 1.3_f32 },
                                            node_stroke_color,
                                        ),
                                    );
                                    if active {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                                        let text_shape = painter.layout_no_wrap(
                                            tooltip.to_string(),
                                            egui::FontId::proportional(10.0),
                                            theme.text_primary_c32(),
                                        );
                                        let pill_rect = Rect::from_center_size(
                                            Pos2::new(clamped_x, strip_rect.min.y + 10.0),
                                            Vec2::new(text_shape.size().x + 12.0, 16.0),
                                        );
                                        painter.rect_filled(
                                            pill_rect,
                                            Rounding::same(4.0),
                                            ui.visuals().panel_fill.linear_multiply(230.0 / 255.0),
                                        );
                                        painter.rect_stroke(
                                            pill_rect,
                                            Rounding::same(4.0),
                                            Stroke::new(1.0_f32, color),
                                        );
                                        painter.galley(
                                            Pos2::new(
                                                pill_rect.center().x - text_shape.size().x * 0.5,
                                                pill_rect.center().y - text_shape.size().y * 0.5,
                                            ),
                                            text_shape,
                                            theme.text_primary_c32(),
                                        );
                                        if is_primary_down
                                            && state.dragging_envelope_pt.is_none()
                                            && state.dragging_phoneme_handle.is_none()
                                            && state.dragging_subphoneme_boundary.is_none()
                                        {
                                            on_before_change();
                                            state.dragging_envelope_pt = Some((note_index, pt_i));
                                            state.selected_note_index = Some(note_index);
                                        }
                                        if ui.input(|i| i.pointer.secondary_clicked()) {
                                            on_before_change();
                                            pending_note_edits.push((
                                                note_index,
                                                Box::new(move |note| {
                                                    note.envelope.reset_point(pt_i);
                                                    note.envelope.normalize(note.duration_ms);
                                                }),
                                            ));
                                            state.continuous_edit_dirty = true;
                                            on_note_changed();
                                        }
                                    }
                                }
                            }

                            if note.envelope.crossfade_ms > 0.0 {
                                let xfade_x =
                                    x_start - (note.envelope.crossfade_ms * px_per_ms) as f32;
                                let xfade_pos =
                                    Pos2::new(xfade_x, y_top + (y_bottom - y_top) * 0.5);
                                if xfade_pos.x >= strip_rect.min.x - 10.0
                                    && xfade_pos.x <= strip_rect.max.x + 10.0
                                {
                                    let clamped_x =
                                        xfade_pos.x.clamp(strip_rect.min.x, strip_rect.max.x);
                                    let draw_pos = Pos2::new(clamped_x, xfade_pos.y);
                                    let is_dragging_this =
                                        state.dragging_envelope_pt == Some((note_index, 5));
                                    let mut is_hover = false;
                                    if let Some(cursor_pos) = pointer_pos {
                                        is_hover = (cursor_pos.x - clamped_x).abs() <= 10.0
                                            && (cursor_pos.y - draw_pos.y).abs() <= 10.0;
                                    }
                                    let active = is_hover || is_dragging_this;
                                    let color = theme.note_hover_c32();
                                    let node_stroke_color = if active {
                                        theme.note_stroke_c32()
                                    } else {
                                        color
                                    };
                                    let node_fill = if active {
                                        color
                                    } else {
                                        ui.visuals().panel_fill
                                    };
                                    painter.circle(
                                        draw_pos,
                                        if active {
                                            circle_radius + 1.8
                                        } else {
                                            circle_radius
                                        },
                                        node_fill,
                                        Stroke::new(
                                            if active { 2.0_f32 } else { 1.3_f32 },
                                            node_stroke_color,
                                        ),
                                    );
                                    if active {
                                        ui.ctx()
                                            .set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                        let tooltip = format!(
                                            "Crossfade: {:.1}ms",
                                            note.envelope.crossfade_ms
                                        );
                                        let text_shape = painter.layout_no_wrap(
                                            tooltip,
                                            egui::FontId::proportional(10.0),
                                            theme.text_primary_c32(),
                                        );
                                        let pill_rect = Rect::from_center_size(
                                            Pos2::new(clamped_x, strip_rect.min.y + 10.0),
                                            Vec2::new(text_shape.size().x + 12.0, 16.0),
                                        );
                                        painter.rect_filled(
                                            pill_rect,
                                            Rounding::same(4.0),
                                            ui.visuals().panel_fill.linear_multiply(230.0 / 255.0),
                                        );
                                        painter.rect_stroke(
                                            pill_rect,
                                            Rounding::same(4.0),
                                            Stroke::new(1.0_f32, color),
                                        );
                                        painter.galley(
                                            Pos2::new(
                                                pill_rect.center().x - text_shape.size().x * 0.5,
                                                pill_rect.center().y - text_shape.size().y * 0.5,
                                            ),
                                            text_shape,
                                            theme.text_primary_c32(),
                                        );
                                        if is_primary_down
                                            && state.dragging_envelope_pt.is_none()
                                            && state.dragging_phoneme_handle.is_none()
                                            && state.dragging_subphoneme_boundary.is_none()
                                        {
                                            on_before_change();
                                            state.dragging_envelope_pt = Some((note_index, 5));
                                            state.selected_note_index = Some(note_index);
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // OpenUtau shows every resolved phoneme, including a
                    // single-phoneme note.  The pink onset line is the visual
                    // anchor used to edit phoneme timing.
                    if !subphonemes.is_empty() {
                        for (index, (label, rel_pos, duration)) in subphonemes.iter().enumerate() {
                            let seg_start_x = x_start + (*rel_pos * px_per_ms) as f32;
                            let seg_end_x = x_start + ((*rel_pos + *duration) * px_per_ms) as f32;
                            let visible_start = seg_start_x.max(strip_rect.min.x);
                            let visible_end = seg_end_x.min(strip_rect.max.x);

                            if is_diffsinger {
                                let phone_offset = note
                                    .phoneme_overrides
                                    .iter()
                                    .find(|item| item.index == index)
                                    .and_then(|item| item.offset_ms)
                                    .filter(|value| value.is_finite())
                                    .unwrap_or(0.0);
                                let phone_visual_start =
                                    x_start + ((*rel_pos + phone_offset) * px_per_ms) as f32;
                                let phone_visual_end = seg_end_x;
                                let phone_left = phone_visual_start.max(strip_rect.min.x);
                                let phone_right = phone_visual_end.min(strip_rect.max.x);
                                let fill =
                                    ui.visuals()
                                        .hyperlink_color
                                        .linear_multiply(if is_selected {
                                            105.0 / 255.0
                                        } else {
                                            70.0 / 255.0
                                        });
                                let phone_rect = Rect::from_min_max(
                                    Pos2::new(phone_left, y_top + 5.0),
                                    Pos2::new(phone_right.max(phone_left + 1.0), y_bottom - 5.0),
                                );
                                painter.rect_filled(phone_rect, Rounding::same(3.0), fill);
                                if phone_rect.width() > 22.0 {
                                    painter.text(
                                        phone_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        format!("{} · {:.0}ms", label, (*duration - phone_offset)),
                                        egui::FontId::proportional(10.0),
                                        ui.visuals().text_color(),
                                    );
                                }
                            } else {
                                // OpenUtau-style phoneme canvas: fixed blue lane,
                                // five effective points, and no theme-colour or
                                // note-level overlay. The points are resolved once
                                // from the same envelope model used by the renderer.
                                let cached_phone = state
                                    .note_phonemes_cache
                                    .get(note_index)
                                    .and_then(|phones| phones.get(index));
                                // The lane never guesses from a note-level oto.ini
                                // entry. It paints the exact five points resolved
                                // for this phoneme by the OpenUtau timing model.
                                let points = cached_phone
                                    .map(|phone| phone.envelope_points)
                                    .unwrap_or([(0.0, 0.0); 5]);
                                let point_positions: Vec<Pos2> = points
                                    .iter()
                                    .map(|(time, level)| {
                                        Pos2::new(
                                            x_start + ((*rel_pos + *time) * px_per_ms) as f32,
                                            y_bottom
                                                - (level.clamp(0.0, 2.0) as f32)
                                                    * (y_bottom - y_top)
                                                    * 0.5,
                                        )
                                    })
                                    .collect();
                                let block_left = point_positions
                                    .first()
                                    .map_or(seg_start_x, |point| point.x)
                                    .min(seg_end_x);
                                let block_right = point_positions
                                    .last()
                                    .map_or(seg_end_x, |point| point.x)
                                    .max(seg_end_x);
                                let lane_fill = if is_selected {
                                    ui.visuals().hyperlink_color.linear_multiply(115.0 / 255.0)
                                } else {
                                    ui.visuals().hyperlink_color.linear_multiply(105.0 / 255.0)
                                };
                                let lane_stroke = if is_selected {
                                    ui.visuals().hyperlink_color
                                } else {
                                    ui.visuals().hyperlink_color
                                };
                                // `convex_polygon` cannot represent an envelope
                                // with valleys: egui triangulates it as a fan,
                                // producing the broken blue triangles seen in the
                                // lane. Fill each monotonic segment independently
                                // with a convex quad instead.
                                let fill_segment = |a: Pos2, b: Pos2| {
                                    painter.add(egui::Shape::convex_polygon(
                                        vec![
                                            a,
                                            b,
                                            Pos2::new(b.x, y_bottom),
                                            Pos2::new(a.x, y_bottom),
                                        ],
                                        lane_fill,
                                        Stroke::NONE,
                                    ));
                                };
                                if let Some(first) = point_positions.first().copied() {
                                    fill_segment(Pos2::new(block_left, first.y), first);
                                }
                                for pair in point_positions.windows(2) {
                                    fill_segment(pair[0], pair[1]);
                                }
                                if let Some(last) = point_positions.last().copied() {
                                    fill_segment(last, Pos2::new(block_right, last.y));
                                }
                                painter.line_segment(
                                    [
                                        Pos2::new(block_left, y_bottom),
                                        Pos2::new(block_right, y_bottom),
                                    ],
                                    Stroke::new(1.2_f32, lane_stroke),
                                );
                                for pair in point_positions.windows(2) {
                                    painter.line_segment(
                                        [pair[0], pair[1]],
                                        Stroke::new(1.25_f32, lane_stroke),
                                    );
                                }
                                let block_response = ui.interact(
                                    Rect::from_min_max(
                                        Pos2::new(block_left.max(strip_rect.min.x), y_top),
                                        Pos2::new(block_right.min(strip_rect.max.x), y_bottom),
                                    ),
                                    ui.id().with(("phoneme_envelope_block", note_index, index)),
                                    Sense::click(),
                                );
                                if block_response.clicked() {
                                    state.selected_note_index = Some(note_index);
                                }
                                if block_response.secondary_clicked() {
                                    on_before_change();
                                    pending_note_edits.push((
                                        note_index,
                                        Box::new(move |note| {
                                            if let Some(override_item) = note
                                                .phoneme_overrides
                                                .iter_mut()
                                                .find(|item| item.index == index)
                                            {
                                                // Equivalent to OpenUtau's "clear phoneme
                                                // timing": the canvas edits timing deltas,
                                                // never an independent P1-P5 shape.
                                                override_item.preutter_delta_ms = None;
                                                override_item.overlap_delta_ms = None;
                                                override_item.attack_time_delta_ms = None;
                                                override_item.release_time_delta_ms = None;
                                            }
                                        }),
                                    ));
                                    state.continuous_edit_dirty = true;
                                    on_note_changed();
                                }
                                for (point_index, point) in point_positions.iter().enumerate() {
                                    // OpenUtau exposes P0, P1, P3 and P4 as
                                    // timing handles. P2 is the computed sustain
                                    // point and is intentionally not draggable.
                                    let overlap_target =
                                        phoneme_successors.get(&(note_index, index)).copied();
                                    let editable = matches!(point_index, 0 | 1 | 3)
                                        || (point_index == 4 && overlap_target.is_some());
                                    if point.x >= strip_rect.min.x - 5.0
                                        && point.x <= strip_rect.max.x + 5.0
                                    {
                                        let point_pos = point.clamp(
                                            Pos2::new(strip_rect.min.x, y_top),
                                            Pos2::new(strip_rect.max.x, y_bottom),
                                        );
                                        let point_response = ui.interact(
                                            Rect::from_center_size(point_pos, Vec2::splat(18.0)),
                                            ui.id().with((
                                                "phoneme_envelope_point",
                                                note_index,
                                                index,
                                                point_index,
                                            )),
                                            if editable {
                                                Sense::click_and_drag()
                                            } else {
                                                Sense::hover()
                                            },
                                        );
                                        let hovered = point_response.hovered();
                                        let dragging = state.dragging_phoneme_envelope_pt
                                            == Some((note_index, index, point_index));
                                        painter.circle_filled(
                                            point_pos,
                                            if hovered || dragging { 4.5 } else { 3.2 },
                                            if hovered || dragging {
                                                ui.visuals().hyperlink_color
                                            } else {
                                                ui.visuals().hyperlink_color
                                            },
                                        );
                                        if editable && (hovered || dragging) {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                                            if point_response.drag_started()
                                                && state.dragging_phoneme_envelope_pt.is_none()
                                                && state.dragging_phoneme_handle.is_none()
                                                && state.dragging_subphoneme_boundary.is_none()
                                            {
                                                on_before_change();
                                                let (target_note, target_index) = if point_index
                                                    == 4
                                                {
                                                    overlap_target.unwrap_or((note_index, index))
                                                } else {
                                                    (note_index, index)
                                                };
                                                if target_note == note_index
                                                    && !note
                                                        .phoneme_overrides
                                                        .iter()
                                                        .any(|item| item.index == target_index)
                                                {
                                                    pending_note_edits.push((
                                                        note_index,
                                                        Box::new(move |note| {
                                                            note.phoneme_overrides.push(
                                                                crate::project::model::UPhonemeOverride {
                                                                    index: target_index,
                                                                    ..Default::default()
                                                                },
                                                            );
                                                        }),
                                                    ));
                                                }
                                                state.dragging_phoneme_envelope_pt =
                                                    Some((target_note, target_index, point_index));
                                                state.selected_note_index = Some(note_index);
                                            }
                                        }
                                        if point_response.clicked() {
                                            state.selected_note_index = Some(note_index);
                                        }
                                        if point_response.secondary_clicked() {
                                            on_before_change();
                                            let (target_note, target_index) = if point_index == 4 {
                                                overlap_target.unwrap_or((note_index, index))
                                            } else {
                                                (note_index, index)
                                            };
                                            if target_note == note_index {
                                                pending_note_edits.push((
                                                    note_index,
                                                    Box::new(move |note| {
                                                        if let Some(override_item) = note
                                                            .phoneme_overrides
                                                            .iter_mut()
                                                            .find(|item| item.index == target_index)
                                                        {
                                                            match point_index {
                                                                0 => override_item.preutter_delta_ms = None,
                                                                1 => {
                                                                    override_item.attack_time_delta_ms =
                                                                        None
                                                                }
                                                                3 => {
                                                                    override_item.release_time_delta_ms =
                                                                        None
                                                                }
                                                                4 => override_item.overlap_delta_ms = None,
                                                                _ => {}
                                                            }
                                                        }
                                                    }),
                                                ));
                                            }
                                            state.continuous_edit_dirty = true;
                                            on_note_changed();
                                        }
                                    }
                                }

                                if let Some((drag_note, drag_phoneme, drag_point)) =
                                    state.dragging_phoneme_envelope_pt
                                {
                                    if drag_note == note_index && drag_phoneme == index {
                                        if let Some(cursor) = pointer_pos {
                                            let time = ((cursor.x - x_start) as f64 / px_per_ms
                                                - *rel_pos)
                                                .clamp(-2_000.0, (*duration).max(1.0) + 2_000.0);
                                            if let Some(override_item) = note
                                                .phoneme_overrides
                                                .iter()
                                                .find(|item| item.index == index)
                                            {
                                                let current_delta = match drag_point {
                                                    1 => override_item
                                                        .attack_time_delta_ms
                                                        .unwrap_or(0.0),
                                                    3 => override_item
                                                        .release_time_delta_ms
                                                        .unwrap_or(0.0),
                                                    _ => 0.0,
                                                };
                                                let auto_preutter = cached_phone
                                                    .map_or(0.0, |p| p.auto_preutter_ms);
                                                let fade_out = cached_phone.map_or(35.0, |p| {
                                                    if p.tail_overlap_ms > 0.0 {
                                                        p.tail_overlap_ms
                                                    } else {
                                                        35.0
                                                    }
                                                });
                                                let p1_x = points[1].0;
                                                let p2_x = points[2].0;
                                                let p4_x = points[4].0;
                                                let overlap_base = cached_phone.map_or(0.0, |p| {
                                                    -p.preutter_ms + p.auto_overlap_ms
                                                });
                                                if matches!(drag_point, 0 | 1 | 3 | 4) {
                                                    pending_note_edits.push((
                                                        note_index,
                                                        Box::new(move |note| {
                                                            if let Some(override_item) = note
                                                                .phoneme_overrides
                                                                .iter_mut()
                                                                .find(|item| item.index == index)
                                                            {
                                                                match drag_point {
                                                                    0 => {
                                                                        override_item.preutter_delta_ms =
                                                                            Some(
                                                                                (-time - auto_preutter)
                                                                                    .clamp(-2_000.0, 2_000.0),
                                                                            );
                                                                    }
                                                                    1 => {
                                                                        let base = p1_x - current_delta;
                                                                        override_item.attack_time_delta_ms =
                                                                            Some(
                                                                                (time - base)
                                                                                    .clamp(-2_000.0, 2_000.0),
                                                                            );
                                                                    }
                                                                    3 => {
                                                                        let base = p2_x.max(p4_x - fade_out);
                                                                        override_item.release_time_delta_ms =
                                                                            Some(
                                                                                (base - time)
                                                                                    .clamp(-2_000.0, 2_000.0),
                                                                            );
                                                                    }
                                                                    4 => {
                                                                        override_item.overlap_delta_ms =
                                                                            Some(
                                                                                (time - overlap_base)
                                                                                    .clamp(-2_000.0, 2_000.0),
                                                                            );
                                                                    }
                                                                    _ => {}
                                                                }
                                                            }
                                                        }),
                                                    ));
                                                    state.continuous_edit_dirty = true;
                                                }
                                            } else {
                                                pending_note_edits.push((
                                                    note_index,
                                                    Box::new(move |note| {
                                                        note.phoneme_overrides.push(
                                                            crate::project::model::UPhonemeOverride {
                                                                index,
                                                                ..Default::default()
                                                            },
                                                        );
                                                    }),
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                            if !is_diffsinger
                                && index + 1 < subphonemes.len()
                                && seg_end_x > seg_start_x
                            {
                                let overlap_ms = state
                                    .note_phonemes_cache
                                    .get(note_index)
                                    .and_then(|phones| phones.get(index))
                                    .map_or(0.0, |phone| finite_or_zero(phone.overlap_ms));
                                let next_start =
                                    x_start + (subphonemes[index + 1].1 * px_per_ms) as f32;
                                let x_left = (seg_end_x - (overlap_ms.max(0.0) * px_per_ms) as f32)
                                    .max(seg_start_x);
                                let x_right = next_start.min(seg_end_x + 24.0);
                                if x_right > x_left + 1.0 {
                                    painter.line_segment(
                                        [Pos2::new(x_left, y_top), Pos2::new(x_right, y_bottom)],
                                        Stroke::new(1.0_f32, ui.visuals().hyperlink_color),
                                    );
                                    painter.line_segment(
                                        [Pos2::new(x_left, y_bottom), Pos2::new(x_right, y_top)],
                                        Stroke::new(1.0_f32, ui.visuals().hyperlink_color),
                                    );
                                }
                            }

                            if is_diffsinger {
                                let offset_ms = note
                                    .phoneme_overrides
                                    .iter()
                                    .find(|item| item.index == index)
                                    .and_then(|item| item.offset_ms)
                                    .filter(|value| value.is_finite())
                                    .unwrap_or(0.0);
                                let onset_x = x_start + ((*rel_pos + offset_ms) * px_per_ms) as f32;
                                if onset_x >= strip_rect.min.x - 12.0
                                    && onset_x <= strip_rect.max.x + 12.0
                                {
                                    let hit = ui.interact(
                                        Rect::from_center_size(
                                            Pos2::new(onset_x, y_top + 1.0),
                                            Vec2::new(18.0, 20.0),
                                        ),
                                        ui.id().with(("diffsinger_phone_onset", note_index, index)),
                                        Sense::click_and_drag(),
                                    );
                                    let active = hit.hovered()
                                        || state
                                            .dragging_diffsinger_phone_onset
                                            .is_some_and(|(n, i, _)| n == note_index && i == index);
                                    painter.line_segment(
                                        [Pos2::new(onset_x, y_top), Pos2::new(onset_x, y_bottom)],
                                        Stroke::new(
                                            if active { 3.0_f32 } else { 1.5_f32 },
                                            if active {
                                                theme.note_hover_c32()
                                            } else {
                                                ui.visuals().hyperlink_color
                                            },
                                        ),
                                    );
                                    painter.circle_filled(
                                        Pos2::new(onset_x, y_top + 1.0),
                                        if active { 4.0 } else { 3.0 },
                                        ui.visuals().hyperlink_color,
                                    );
                                    if active {
                                        ui.ctx()
                                            .set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                        painter.text(
                                            Pos2::new(onset_x, y_top - 3.0),
                                            egui::Align2::CENTER_BOTTOM,
                                            format!("Início {:+.0}ms", offset_ms),
                                            egui::FontId::proportional(9.0),
                                            theme.text_primary_c32(),
                                        );
                                    }
                                    if hit.drag_started()
                                        && state.dragging_diffsinger_phone_onset.is_none()
                                    {
                                        on_before_change();
                                        if !note
                                            .phoneme_overrides
                                            .iter()
                                            .any(|item| item.index == index)
                                        {
                                            pending_note_edits.push((
                                                note_index,
                                                Box::new(move |note| {
                                                    note.phoneme_overrides.push(
                                                        crate::project::model::UPhonemeOverride {
                                                            index,
                                                            ..Default::default()
                                                        },
                                                    );
                                                }),
                                            ));
                                        }
                                        state.dragging_diffsinger_phone_onset =
                                            Some((note_index, index, offset_ms));
                                        state.selected_note_index = Some(note_index);
                                    }
                                }
                            }
                            if !is_diffsinger
                                && seg_start_x >= strip_rect.min.x - 1.0
                                && seg_start_x <= strip_rect.max.x + 1.0
                            {
                                painter.line_segment(
                                    [
                                        Pos2::new(seg_start_x, y_top),
                                        Pos2::new(seg_start_x, y_bottom),
                                    ],
                                    Stroke::new(
                                        1.4_f32,
                                        ui.visuals().error_fg_color.linear_multiply(220.0 / 255.0),
                                    ),
                                );
                            }

                            let badge_x =
                                if seg_start_x < strip_rect.min.x && seg_end_x > strip_rect.min.x {
                                    (strip_rect.min.x + 24.0).min(seg_end_x - 14.0)
                                } else {
                                    ((seg_start_x + seg_end_x) * 0.5)
                                        .clamp(strip_rect.min.x + 18.0, strip_rect.max.x - 18.0)
                                };
                            let badge_y = strip_rect.min.y + 11.0;
                            if badge_x >= strip_rect.min.x && badge_x <= strip_rect.max.x {
                                painter.line_segment(
                                    [
                                        Pos2::new(badge_x, badge_y + 7.0),
                                        Pos2::new(badge_x.clamp(seg_start_x, seg_end_x), y_top),
                                    ],
                                    Stroke::new(
                                        1.0_f32,
                                        ui.visuals().hyperlink_color.linear_multiply(160.0 / 255.0),
                                    ),
                                );
                                let is_editing_this =
                                    state.editing_phoneme_index == Some((note_index, index));
                                let text_shape = painter.layout_no_wrap(
                                    label.clone(),
                                    egui::FontId::proportional(10.0),
                                    theme.text_primary_c32(),
                                );
                                let pill_w = (text_shape.size().x + 12.0).max(28.0);
                                let pill_rect = Rect::from_center_size(
                                    Pos2::new(badge_x, badge_y),
                                    Vec2::new(pill_w, 16.0),
                                );

                                let pill_id = ui.id().with(("subphoneme_pill", note_index, index));
                                let pill_resp = ui.interact(pill_rect, pill_id, Sense::click());
                                if !was_editing_phoneme && pill_resp.double_clicked() {
                                    state.editing_phoneme_index = Some((note_index, index));
                                    state.phoneme_buffer = label.clone();
                                    state.phoneme_needs_select_all = true;
                                    state.selected_note_index = Some(note_index);
                                }
                                if pill_resp.hovered() && !is_editing_this {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    pill_resp.on_hover_ui(|ui| {
                                        ui.set_max_width(280.0);
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new("Diagnóstico do Subfonema")
                                                    .strong()
                                                    .size(11.0)
                                                    .color(theme.accent_c32()),
                                            );
                                            ui.separator();
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("Alias:").strong().size(10.0),
                                                );
                                                ui.label(
                                                    RichText::new(label)
                                                        .color(theme.text_primary_c32())
                                                        .size(10.0),
                                                );
                                            });
                                            if let Some(vb) = voicebank {
                                                if let Some(entry) =
                                                    vb.find_mapped_entry(label, &note.pitch)
                                                {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("oto.ini:")
                                                                .strong()
                                                                .size(10.0),
                                                        );
                                                        ui.label(
                                                            RichText::new(&entry.alias)
                                                                .color(theme.note_stroke_c32())
                                                                .size(10.0),
                                                        );
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("Amostra:")
                                                                .strong()
                                                                .size(10.0),
                                                        );
                                                        let exists = vb
                                                            .root_path
                                                            .join(&entry.wav_filename)
                                                            .exists();
                                                        let color = if exists {
                                                            ui.visuals().hyperlink_color
                                                        } else {
                                                            ui.visuals().error_fg_color
                                                        };
                                                        ui.label(
                                                            RichText::new(&entry.wav_filename)
                                                                .color(color)
                                                                .size(10.0),
                                                        );
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("Preutter:")
                                                                .size(9.5)
                                                                .color(theme.text_muted_c32()),
                                                        );
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{:.1}ms",
                                                                entry.preutterance
                                                            ))
                                                            .size(9.5),
                                                        );
                                                        ui.label(
                                                            RichText::new("Overlap:")
                                                                .size(9.5)
                                                                .color(theme.text_muted_c32()),
                                                        );
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{:.1}ms",
                                                                entry.overlap
                                                            ))
                                                            .size(9.5),
                                                        );
                                                    });
                                                } else {
                                                    ui.label(
                                                        RichText::new("Não encontrado no oto.ini")
                                                            .color(ui.visuals().warn_fg_color)
                                                            .size(10.0),
                                                    );
                                                }
                                            }
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("Duração:")
                                                        .size(9.5)
                                                        .color(theme.text_muted_c32()),
                                                );
                                                ui.label(
                                                    RichText::new(format!("{:.1}ms", duration))
                                                        .size(9.5),
                                                );
                                            });
                                        });
                                    });
                                }

                                if is_editing_this {
                                    let edit_w = (pill_rect.width().max(65.0)).min(160.0);
                                    let edit_rect = Rect::from_center_size(
                                        Pos2::new(badge_x, badge_y),
                                        Vec2::new(edit_w, 18.0),
                                    );
                                    painter.rect_filled(
                                        edit_rect,
                                        Rounding::same(4.0),
                                        ui.visuals().panel_fill,
                                    );
                                    painter.rect_stroke(
                                        edit_rect,
                                        Rounding::same(4.0),
                                        Stroke::new(1.8_f32, theme.note_stroke_c32()),
                                    );

                                    let text_id = ui.make_persistent_id(format!(
                                        "subphoneme_edit_{}_{}",
                                        note_index, index
                                    ));
                                    if state.phoneme_needs_select_all {
                                        let char_count = state.phoneme_buffer.chars().count();
                                        let mut te_state =
                                            egui::text_edit::TextEditState::default();
                                        te_state.cursor.set_char_range(Some(
                                            egui::text::CCursorRange::two(
                                                egui::text::CCursor::new(0),
                                                egui::text::CCursor::new(char_count),
                                            ),
                                        ));
                                        te_state.store(ui.ctx(), text_id);
                                        state.phoneme_needs_select_all = false;
                                    }

                                    let text_resp = ui.put(
                                        edit_rect,
                                        egui::TextEdit::singleline(&mut state.phoneme_buffer)
                                            .id(text_id)
                                            .text_color(theme.text_primary_c32())
                                            .desired_width(edit_rect.width())
                                            .font(egui::FontId::proportional(11.0))
                                            .margin(egui::Margin::symmetric(4.0, 1.0)),
                                    );

                                    let is_enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    let is_escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
                                    let is_clicked_outside = ui.input(|i| {
                                        i.pointer.button_pressed(egui::PointerButton::Primary)
                                            && i.pointer
                                                .interact_pos()
                                                .is_some_and(|pos| !edit_rect.contains(pos))
                                    });

                                    if !is_enter && !is_escape && !text_resp.lost_focus() {
                                        text_resp.request_focus();
                                    }

                                    if is_escape {
                                        text_resp.surrender_focus();
                                        state.editing_phoneme_index = None;
                                    } else if is_enter
                                        || is_clicked_outside
                                        || text_resp.lost_focus()
                                    {
                                        let new_text = state.phoneme_buffer.trim().to_string();
                                        commit_phoneme_edit = Some((note_index, index, new_text));
                                        text_resp.surrender_focus();
                                        state.editing_phoneme_index = None;
                                    }
                                } else {
                                    painter.rect_filled(
                                        pill_rect,
                                        Rounding::same(4.0),
                                        if is_selected {
                                            ui.visuals().hyperlink_color
                                        } else {
                                            ui.visuals().panel_fill
                                        },
                                    );
                                    painter.rect_stroke(
                                        pill_rect,
                                        Rounding::same(4.0),
                                        Stroke::new(
                                            if is_selected { 1.4_f32 } else { 1.0_f32 },
                                            if is_selected {
                                                theme.note_stroke_c32()
                                            } else {
                                                ui.visuals().hyperlink_color
                                            },
                                        ),
                                    );
                                    let pill_text_color = if is_selected {
                                        theme.readable_text_on([
                                            ui.visuals().hyperlink_color.r(),
                                            ui.visuals().hyperlink_color.g(),
                                            ui.visuals().hyperlink_color.b(),
                                        ])
                                    } else {
                                        theme.text_primary_c32()
                                    };
                                    painter.galley(
                                        Pos2::new(
                                            badge_x - text_shape.size().x * 0.5,
                                            badge_y - text_shape.size().y * 0.5,
                                        ),
                                        text_shape,
                                        pill_text_color,
                                    );
                                }
                            }

                            // The alias pill above the block is the only label
                            // at normal zoom. The old centered label duplicated
                            // aliases and made adjacent phonemes unreadable.
                            if false && visible_end > visible_start + 14.0 {
                                painter.text(
                                    Pos2::new(
                                        (visible_start + visible_end) * 0.5,
                                        (y_top + y_bottom) * 0.5,
                                    ),
                                    egui::Align2::CENTER_CENTER,
                                    format!("{} ({:.0}ms)", label, duration),
                                    egui::FontId::proportional(9.5),
                                    ui.visuals().text_color(),
                                );
                            }

                            if index + 1 < subphonemes.len() {
                                let boundary_index = index + 1;
                                let boundary_offset_ms = *rel_pos + *duration;
                                let boundary_x = x_start + (boundary_offset_ms * px_per_ms) as f32;
                                if boundary_x >= strip_rect.min.x - 8.0
                                    && boundary_x <= strip_rect.max.x + 8.0
                                {
                                    let boundary_x =
                                        boundary_x.clamp(strip_rect.min.x, strip_rect.max.x);
                                    let color = ui.visuals().error_fg_color;
                                    let separator_hit_rect = Rect::from_min_max(
                                        Pos2::new(boundary_x - 9.0, y_top - 2.0),
                                        Pos2::new(boundary_x + 9.0, y_bottom + 2.0),
                                    );
                                    let separator_response = (!is_diffsinger).then(|| {
                                        ui.interact(
                                            separator_hit_rect,
                                            ui.id().with((
                                                "subphoneme_boundary",
                                                note_index,
                                                boundary_index,
                                            )),
                                            Sense::click_and_drag(),
                                        )
                                    });
                                    let is_hovered = separator_response
                                        .as_ref()
                                        .is_some_and(|response| response.hovered());
                                    let is_dragging = state
                                        .dragging_subphoneme_boundary
                                        .is_some_and(|(drag_note, drag_boundary, _, _)| {
                                            drag_note == note_index
                                                && drag_boundary == boundary_index
                                        });
                                    let separator_color = if is_hovered || is_dragging {
                                        theme.note_hover_c32()
                                    } else {
                                        color
                                    };
                                    painter.line_segment(
                                        [
                                            Pos2::new(boundary_x, y_top),
                                            Pos2::new(boundary_x, y_bottom),
                                        ],
                                        Stroke::new(
                                            if is_hovered || is_dragging {
                                                3.5_f32
                                            } else {
                                                2.0_f32
                                            },
                                            separator_color,
                                        ),
                                    );
                                    painter.circle(
                                        Pos2::new(boundary_x, y_top),
                                        4.0,
                                        separator_color,
                                        Stroke::new(1.0_f32, ui.visuals().text_color()),
                                    );
                                    painter.circle(
                                        Pos2::new(boundary_x, y_bottom),
                                        4.0,
                                        separator_color,
                                        Stroke::new(1.0_f32, ui.visuals().text_color()),
                                    );
                                    if is_hovered || is_dragging {
                                        ui.ctx()
                                            .set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                        if let Some(pos) = pointer_pos {
                                            painter.text(
                                                Pos2::new(boundary_x, y_top - 4.0),
                                                egui::Align2::CENTER_BOTTOM,
                                                format!(
                                                    "Divisão: {:.0}ms (arraste para esticar)",
                                                    boundary_offset_ms
                                                ),
                                                egui::FontId::proportional(10.0),
                                                theme.text_primary_c32(),
                                            );
                                            if separator_response.as_ref().is_some_and(|response| {
                                                response
                                                    .drag_started_by(egui::PointerButton::Primary)
                                            }) {
                                                on_before_change();
                                                let init_val = if can_edit_manual_split {
                                                    if note.phoneme_durations_ms.len()
                                                        != subphonemes.len()
                                                    {
                                                        let init_durs: Vec<f64> = subphonemes
                                                            .iter()
                                                            .map(|s| s.2)
                                                            .collect();
                                                        let first_val = init_durs
                                                            .get(boundary_index - 1)
                                                            .copied()
                                                            .unwrap_or(50.0);
                                                        pending_note_edits.push((
                                                            note_index,
                                                            Box::new(move |note| {
                                                                note.phoneme_durations_ms =
                                                                    init_durs;
                                                            }),
                                                        ));
                                                        first_val
                                                    } else {
                                                        note.phoneme_durations_ms
                                                            .get(boundary_index - 1)
                                                            .copied()
                                                            .unwrap_or(50.0)
                                                    }
                                                } else {
                                                    note.phoneme_overrides
                                                        .iter()
                                                        .find(|item| item.index == boundary_index)
                                                        .and_then(|item| item.offset_ms)
                                                        .filter(|v| v.is_finite())
                                                        .unwrap_or(0.0)
                                                };
                                                state.dragging_subphoneme_boundary = Some((
                                                    note_index,
                                                    boundary_index,
                                                    pos.x + timeline_scroll_x,
                                                    init_val,
                                                ));
                                                state.selected_note_index = Some(note_index);
                                            }
                                            if separator_response.as_ref().is_some_and(|response| {
                                                response.secondary_clicked()
                                                    || response.double_clicked()
                                            }) {
                                                on_before_change();
                                                if can_edit_manual_split {
                                                    pending_note_edits.push((
                                                        note_index,
                                                        Box::new(|note| {
                                                            note.phoneme_durations_ms.clear();
                                                        }),
                                                    ));
                                                } else {
                                                    pending_note_edits.push((
                                                        note_index,
                                                        Box::new(move |note| {
                                                            if let Some(item) = note
                                                                .phoneme_overrides
                                                                .iter_mut()
                                                                .find(|item| {
                                                                    item.index == boundary_index
                                                                })
                                                            {
                                                                item.offset_ms = None;
                                                            }
                                                        }),
                                                    ));
                                                }
                                                state.phoneme_cache_hash = 0;
                                                state.continuous_edit_dirty = true;
                                                on_note_changed();
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        let badge_x = if x_start < strip_rect.min.x && x_end > strip_rect.min.x {
                            (strip_rect.min.x + 28.0).min(x_end - 16.0)
                        } else if x_start > strip_rect.max.x && x_start < strip_rect.max.x + 80.0 {
                            strip_rect.max.x - 28.0
                        } else {
                            x_start + 12.0
                        };
                        let badge_y = strip_rect.min.y + 11.0;
                        if badge_x >= strip_rect.min.x - 10.0 && badge_x <= strip_rect.max.x + 10.0
                        {
                            painter.line_segment(
                                [
                                    Pos2::new(badge_x, badge_y + 7.0),
                                    Pos2::new(badge_x.clamp(x_start, x_end), y_top),
                                ],
                                Stroke::new(
                                    1.0_f32,
                                    ui.visuals().hyperlink_color.linear_multiply(160.0 / 255.0),
                                ),
                            );
                        }
                        let prev_v = prior_lyric
                            .as_deref()
                            .and_then(|l| l.chars().last())
                            .unwrap_or('-');
                        let display_alias = if is_plus {
                            format!("+ {}", lyric_trimmed)
                        } else if has_previous_adjacent {
                            format!("{} {}", prev_v, lyric_trimmed)
                        } else {
                            format!("- {}", lyric_trimmed)
                        };
                        let has_mod = note.expressions.consonant_timing_offset_ms.abs() > 0.5
                            || note.expressions.preutter_offset_ms.abs() > 0.5
                            || note.expressions.overlap_offset_ms.abs() > 0.5
                            || !note.phoneme_durations_ms.is_empty();
                        let badge_text = if has_mod {
                            format!("{}*", display_alias)
                        } else {
                            display_alias
                        };
                        let text_shape = painter.layout_no_wrap(
                            badge_text,
                            egui::FontId::proportional(10.0),
                            theme.text_primary_c32(),
                        );
                        let pill_w = (text_shape.size().x + 12.0).max(28.0);
                        let pill_rect = Rect::from_center_size(
                            Pos2::new(badge_x, badge_y),
                            Vec2::new(pill_w, 16.0),
                        );

                        let is_editing_this = state.editing_phoneme_index == Some((note_index, 0));
                        let pill_id = ui.id().with(("phoneme_pill_single", note_index));
                        let pill_resp = ui.interact(pill_rect, pill_id, Sense::click());
                        if !was_editing_phoneme && pill_resp.double_clicked() {
                            state.editing_phoneme_index = Some((note_index, 0));
                            state.phoneme_buffer = lyric_trimmed.clone();
                            state.phoneme_needs_select_all = true;
                            state.selected_note_index = Some(note_index);
                        }
                        if pill_resp.hovered() && !is_editing_this {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            pill_resp.on_hover_ui(|ui| {
                                ui.set_max_width(280.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new("Diagnóstico do Fonema")
                                            .strong()
                                            .size(11.0)
                                            .color(theme.accent_c32()),
                                    );
                                    ui.separator();
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Letra / Alias:").strong().size(10.0),
                                        );
                                        ui.label(
                                            RichText::new(&lyric_trimmed)
                                                .color(theme.text_primary_c32())
                                                .size(10.0),
                                        );
                                    });
                                    if let Some(vb) = voicebank {
                                        if let Some(entry) =
                                            vb.find_mapped_entry(&lyric_trimmed, &note.pitch)
                                        {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("oto.ini:").strong().size(10.0),
                                                );
                                                ui.label(
                                                    RichText::new(&entry.alias)
                                                        .color(theme.note_stroke_c32())
                                                        .size(10.0),
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("Amostra:").strong().size(10.0),
                                                );
                                                let exists =
                                                    vb.root_path.join(&entry.wav_filename).exists();
                                                let color = if exists {
                                                    ui.visuals().hyperlink_color
                                                } else {
                                                    ui.visuals().error_fg_color
                                                };
                                                ui.label(
                                                    RichText::new(&entry.wav_filename)
                                                        .color(color)
                                                        .size(10.0),
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("Preutter:")
                                                        .size(9.5)
                                                        .color(theme.text_muted_c32()),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{:.1}ms (ativo: {:.1}ms)",
                                                        entry.preutterance, active_preutter_ms
                                                    ))
                                                    .size(9.5),
                                                );
                                            });
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("Overlap:")
                                                        .size(9.5)
                                                        .color(theme.text_muted_c32()),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{:.1}ms (ativo: {:.1}ms)",
                                                        entry.overlap, active_overlap_ms
                                                    ))
                                                    .size(9.5),
                                                );
                                            });
                                        } else {
                                            ui.label(
                                                RichText::new("Não encontrado no oto.ini")
                                                    .color(ui.visuals().warn_fg_color)
                                                    .size(10.0),
                                            );
                                        }
                                    }
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Duração da Nota:")
                                                .size(9.5)
                                                .color(theme.text_muted_c32()),
                                        );
                                        ui.label(
                                            RichText::new(format!("{:.0}ms", note.duration_ms))
                                                .size(9.5),
                                        );
                                    });
                                });
                            });
                        }

                        if is_editing_this {
                            let edit_w = (pill_rect.width().max(65.0)).min(160.0);
                            let edit_rect = Rect::from_center_size(
                                Pos2::new(badge_x, badge_y),
                                Vec2::new(edit_w, 18.0),
                            );
                            painter.rect_filled(
                                edit_rect,
                                Rounding::same(4.0),
                                ui.visuals().panel_fill,
                            );
                            painter.rect_stroke(
                                edit_rect,
                                Rounding::same(4.0),
                                Stroke::new(1.8_f32, theme.note_stroke_c32()),
                            );

                            let text_id = ui.make_persistent_id(format!(
                                "phoneme_pill_single_edit_{}",
                                note_index
                            ));
                            if state.phoneme_needs_select_all {
                                let char_count = state.phoneme_buffer.chars().count();
                                let mut te_state = egui::text_edit::TextEditState::default();
                                te_state.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::two(
                                        egui::text::CCursor::new(0),
                                        egui::text::CCursor::new(char_count),
                                    ),
                                ));
                                te_state.store(ui.ctx(), text_id);
                                state.phoneme_needs_select_all = false;
                            }

                            let text_resp = ui.put(
                                edit_rect,
                                egui::TextEdit::singleline(&mut state.phoneme_buffer)
                                    .id(text_id)
                                    .text_color(theme.text_primary_c32())
                                    .desired_width(edit_rect.width())
                                    .font(egui::FontId::proportional(11.0))
                                    .margin(egui::Margin::symmetric(4.0, 1.0)),
                            );

                            let is_enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let is_escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
                            let is_clicked_outside = ui.input(|i| {
                                i.pointer.button_pressed(egui::PointerButton::Primary)
                                    && i.pointer
                                        .interact_pos()
                                        .is_some_and(|pos| !edit_rect.contains(pos))
                            });

                            if !is_enter && !is_escape && !text_resp.lost_focus() {
                                text_resp.request_focus();
                            }

                            if is_escape {
                                text_resp.surrender_focus();
                                state.editing_phoneme_index = None;
                            } else if is_enter || is_clicked_outside || text_resp.lost_focus() {
                                let new_text = state.phoneme_buffer.trim().to_string();
                                commit_phoneme_edit = Some((note_index, 0, new_text));
                                text_resp.surrender_focus();
                                state.editing_phoneme_index = None;
                            }
                        } else {
                            painter.rect_filled(
                                pill_rect,
                                Rounding::same(4.0),
                                if is_selected {
                                    ui.visuals().panel_fill
                                } else {
                                    ui.visuals().panel_fill
                                },
                            );
                            painter.rect_stroke(
                                pill_rect,
                                Rounding::same(4.0),
                                Stroke::new(
                                    if is_selected { 1.4_f32 } else { 1.0_f32 },
                                    if is_selected {
                                        theme.note_stroke_c32()
                                    } else {
                                        ui.visuals().hyperlink_color
                                    },
                                ),
                            );
                            painter.galley(
                                Pos2::new(
                                    badge_x - text_shape.size().x * 0.5,
                                    badge_y - text_shape.size().y * 0.5,
                                ),
                                text_shape,
                                theme.text_primary_c32(),
                            );
                        }
                    }

                    // Interactive Consonant Timing Control (stretching/compressing consonant length by click & drag)
                    if !is_plus
                        && !is_diffsinger
                        && active_consonant_ms > 0.0
                        && consonant_x > x_start + 2.0
                        && consonant_x < x_end - 2.0
                    {
                        let vis_left = x_start.max(strip_rect.min.x);
                        let vis_right = consonant_x.min(strip_rect.max.x);
                        if vis_right > vis_left + 1.0 {
                            let c_rect = Rect::from_min_max(
                                Pos2::new(vis_left, y_top + 1.0),
                                Pos2::new(vis_right, y_bottom - 1.0),
                            );
                            painter.rect_filled(
                                c_rect,
                                Rounding::ZERO,
                                theme.c32_alpha(
                                    theme.accent_color,
                                    if is_selected { 0.16 } else { 0.10 },
                                ),
                            );
                        }
                        if consonant_x >= strip_rect.min.x - 8.0
                            && consonant_x <= strip_rect.max.x + 8.0
                        {
                            let clamped_cx = consonant_x.clamp(strip_rect.min.x, strip_rect.max.x);
                            let base_cx = (x_start
                                + (base_consonant_ms * px_per_ms) as f32)
                                .clamp(strip_rect.min.x, strip_rect.max.x);
                            if (base_cx - clamped_cx).abs() > 1.0 {
                                let adjustment_color = if active_consonant_ms < base_consonant_ms {
                                    ui.visuals().warn_fg_color
                                } else {
                                    theme.accent_c32()
                                };
                                let delta_rect = Rect::from_min_max(
                                    Pos2::new(base_cx.min(clamped_cx), y_top + 1.0),
                                    Pos2::new(base_cx.max(clamped_cx), y_bottom - 1.0),
                                );
                                painter.rect_filled(
                                    delta_rect,
                                    Rounding::ZERO,
                                    adjustment_color.linear_multiply(0.28),
                                );
                                painter.line_segment(
                                    [
                                        Pos2::new(base_cx, y_top + 2.0),
                                        Pos2::new(base_cx, y_bottom - 2.0),
                                    ],
                                    Stroke::new(
                                        1.0_f32,
                                        theme.text_muted_c32().linear_multiply(0.85),
                                    ),
                                );
                            }
                            let handle_hit = Rect::from_min_max(
                                Pos2::new(clamped_cx - 7.0, y_top - 2.0),
                                Pos2::new(clamped_cx + 7.0, y_bottom + 2.0),
                            );
                            let handle_resp = ui.interact(
                                handle_hit,
                                ui.id().with(("consonant_timing_handle", note_index)),
                                Sense::click_and_drag(),
                            );
                            let is_dragging_this = state.dragging_phoneme_handle.is_some_and(
                                |(d_note, d_kind, _, _)| d_note == note_index && d_kind == 2,
                            );
                            let is_hover = handle_resp.hovered()
                                || pointer_pos.is_some_and(|pos| handle_hit.contains(pos));
                            let active = is_hover || is_dragging_this;
                            let bar_color = if active {
                                theme.accent_c32()
                            } else if note.expressions.consonant_timing_offset_ms.abs() > 0.5 {
                                theme.c32_alpha(theme.accent_color, 0.88)
                            } else {
                                theme.c32_alpha(theme.note_stroke, 0.72)
                            };
                            painter.line_segment(
                                [
                                    Pos2::new(clamped_cx, y_top),
                                    Pos2::new(clamped_cx, y_bottom),
                                ],
                                Stroke::new(if active { 2.6_f32 } else { 1.5_f32 }, bar_color),
                            );
                            let mid_y = (y_top + y_bottom) * 0.5;
                            painter.circle(
                                Pos2::new(clamped_cx, mid_y),
                                if active { 4.8 } else { 3.4 },
                                if active {
                                    bar_color
                                } else {
                                    ui.visuals().panel_fill
                                },
                                Stroke::new(1.4_f32, bar_color),
                            );
                            if active {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                                let tooltip = format!(
                                    "Consoante: {:.0}ms | base: {:.0}ms | ajuste: {:+.0}ms · {}",
                                    active_consonant_ms,
                                    base_consonant_ms,
                                    note.expressions.consonant_timing_offset_ms,
                                    if note.expressions.consonant_timing_offset_ms < 0.0 {
                                        "estende"
                                    } else if note.expressions.consonant_timing_offset_ms > 0.0 {
                                        "encurta"
                                    } else {
                                        "padrão"
                                    }
                                );
                                let text_shape = painter.layout_no_wrap(
                                    tooltip,
                                    egui::FontId::proportional(10.0),
                                    theme.text_primary_c32(),
                                );
                                let pill_rect = Rect::from_center_size(
                                    Pos2::new(clamped_cx, strip_rect.min.y + 10.0),
                                    Vec2::new(text_shape.size().x + 12.0, 16.0),
                                );
                                painter.rect_filled(
                                    pill_rect,
                                    Rounding::same(4.0),
                                    ui.visuals().panel_fill.linear_multiply(235.0 / 255.0),
                                );
                                painter.rect_stroke(
                                    pill_rect,
                                    Rounding::same(4.0),
                                    Stroke::new(1.0_f32, bar_color),
                                );
                                painter.galley(
                                    Pos2::new(
                                        pill_rect.center().x - text_shape.size().x * 0.5,
                                        pill_rect.center().y - text_shape.size().y * 0.5,
                                    ),
                                    text_shape,
                                    theme.text_primary_c32(),
                                );
                                if (handle_resp.drag_started_by(egui::PointerButton::Primary)
                                    || (is_hover && is_primary_down))
                                    && state.dragging_phoneme_handle.is_none()
                                    && state.dragging_subphoneme_boundary.is_none()
                                    && state.dragging_phoneme_envelope_pt.is_none()
                                {
                                    on_before_change();
                                    let init_timeline_x = pointer_pos
                                        .map(|p| p.x + timeline_scroll_x)
                                        .unwrap_or(clamped_cx + timeline_scroll_x);
                                    state.dragging_phoneme_handle = Some((
                                        note_index,
                                        2,
                                        init_timeline_x,
                                        note.expressions.consonant_timing_offset_ms,
                                    ));
                                    state.selected_note_index = Some(note_index);
                                }
                                if handle_resp.secondary_clicked() || handle_resp.double_clicked() {
                                    on_before_change();
                                    pending_note_edits.push((
                                        note_index,
                                        Box::new(|note| {
                                            note.expressions.consonant_timing_offset_ms = 0.0;
                                        }),
                                    ));
                                    state.phoneme_cache_hash = 0;
                                    state.continuous_edit_dirty = true;
                                    on_note_changed();
                                }
                            }
                        }
                    }

                    if let Some((drag_idx, drag_kind, init_x, init_val)) =
                        state.dragging_phoneme_handle
                    {
                        if drag_idx == note_index {
                            if let Some(pos) = pointer_pos {
                                let delta_px = (pos.x + timeline_scroll_x) - init_x;
                                let delta_ms = delta_px as f64 / px_per_ms;
                                pending_note_edits.push((
                                    note_index,
                                    Box::new(move |note| match drag_kind {
                                        0 => {
                                            let preutter = (base_preutter_ms + init_val - delta_ms)
                                                .clamp(0.0, 600.0);
                                            note.expressions.preutter_offset_ms =
                                                preutter - base_preutter_ms;
                                            let overlap = (base_overlap_ms
                                                + note.expressions.overlap_offset_ms)
                                                .clamp(0.0, preutter);
                                            note.expressions.overlap_offset_ms =
                                                overlap - base_overlap_ms;
                                        }
                                        1 => {
                                            let overlap = (base_overlap_ms + init_val + delta_ms)
                                                .clamp(0.0, active_preutter_ms.max(0.0));
                                            note.expressions.overlap_offset_ms =
                                                overlap - base_overlap_ms;
                                        }
                                        2 => {
                                            apply_consonant_timing_drag(
                                                note,
                                                oto_consonant,
                                                init_val,
                                                delta_ms,
                                            );
                                        }
                                        3 => {
                                            let new_pos = (init_val + delta_ms).max(0.0);
                                            let end_time = note.position_ms + note.duration_ms;
                                            if new_pos < end_time - 15.0 {
                                                note.duration_ms = end_time - new_pos;
                                                note.position_ms = new_pos;
                                            }
                                        }
                                        4 => {
                                            let new_fadeout =
                                                (init_val - delta_ms).clamp(0.0, note.duration_ms);
                                            note.envelope.p5 = new_fadeout;
                                        }
                                        5 => {
                                            let new_dur = (init_val + delta_ms).max(20.0);
                                            note.duration_ms = new_dur;
                                        }
                                        _ => {}
                                    }),
                                ));
                                state.continuous_edit_dirty = true;
                            }
                        }
                    }

                    if let Some((drag_idx, pt_idx)) = state.dragging_envelope_pt {
                        if drag_idx == note_index {
                            if let Some(pos) = pointer_pos {
                                let duration = note_duration_ms.max(1.0);
                                let time = ((pos.x - x_start) as f64 / px_per_ms).max(0.0);
                                // UTAU/OpenUtau envelopes use a 0..200% vertical
                                // range.  Keep the editor's input mapping identical
                                // to the renderer (which already supports 200%).
                                let volume = (((y_bottom - pos.y) / (y_bottom - y_top))
                                    .clamp(0.0, 1.0)
                                    as f64)
                                    * 200.0;
                                if pt_idx < 5 {
                                    pending_note_edits.push((
                                        note_index,
                                        Box::new(move |note| {
                                            note.envelope.set_point(pt_idx, time, volume, duration);
                                        }),
                                    ));
                                }
                                state.continuous_edit_dirty = true;
                            }
                        }
                    }

                    if is_diffsinger {
                        if let Some((drag_idx, phone_idx, _initial_offset)) =
                            state.dragging_diffsinger_phone_onset
                        {
                            if drag_idx == note_index {
                                if let (Some(pos), Some((_, rel_pos, _))) =
                                    (pointer_pos, subphonemes.get(phone_idx))
                                {
                                    let offset = ((pos.x - x_start) as f64 / px_per_ms as f64
                                        - *rel_pos)
                                        .clamp(-2_000.0, 2_000.0);
                                    pending_note_edits.push((
                                        note_index,
                                        Box::new(move |note| {
                                            if let Some(item) = note
                                                .phoneme_overrides
                                                .iter_mut()
                                                .find(|item| item.index == phone_idx)
                                            {
                                                item.offset_ms = Some(offset);
                                            }
                                        }),
                                    ));
                                    state.continuous_edit_dirty = true;
                                }
                            }
                        }
                    }

                    if let Some((drag_idx, boundary, init_x, init_val)) =
                        state.dragging_subphoneme_boundary
                    {
                        if drag_idx == note_index && boundary > 0 && boundary < subphonemes.len() {
                            if let Some(pos) = pointer_pos {
                                let delta_px = (pos.x + timeline_scroll_x) - init_x;
                                let delta_ms = delta_px as f64 / px_per_ms;
                                if can_edit_manual_split
                                    && boundary < note.phoneme_durations_ms.len()
                                {
                                    let pair_total = note.phoneme_durations_ms[boundary - 1]
                                        + note.phoneme_durations_ms[boundary];
                                    let min_dur = 15.0f64.min(pair_total / 2.0);
                                    let new_left =
                                        (init_val + delta_ms).clamp(min_dur, pair_total - min_dur);
                                    pending_note_edits.push((
                                        note_index,
                                        Box::new(move |note| {
                                            note.phoneme_durations_ms[boundary - 1] = new_left;
                                            note.phoneme_durations_ms[boundary] =
                                                pair_total - new_left;
                                        }),
                                    ));
                                    state.phoneme_cache_hash = 0;
                                    state.continuous_edit_dirty = true;
                                } else if !can_edit_manual_split {
                                    let prev_dur = subphonemes[boundary - 1].2;
                                    let curr_dur = subphonemes[boundary].2;
                                    let min_delta = -(prev_dur - 15.0).max(0.0);
                                    let max_delta = (curr_dur - 15.0).max(0.0);
                                    let new_offset = (init_val
                                        + delta_ms.clamp(min_delta, max_delta))
                                    .clamp(-500.0, 500.0);
                                    pending_note_edits.push((
                                        note_index,
                                        Box::new(move |note| {
                                            if let Some(item) = note
                                                .phoneme_overrides
                                                .iter_mut()
                                                .find(|item| item.index == boundary)
                                            {
                                                item.offset_ms = Some(new_offset);
                                            } else {
                                                note.phoneme_overrides.push(UPhonemeOverride {
                                                    index: boundary,
                                                    offset_ms: Some(new_offset),
                                                    ..UPhonemeOverride::default()
                                                });
                                            }
                                        }),
                                    ));
                                    state.phoneme_cache_hash = 0;
                                    state.continuous_edit_dirty = true;
                                }
                            }
                        }
                    }
                }

                for (note_idx, apply) in pending_note_edits {
                    if let Some(note) = notes.get_mut(note_idx) {
                        apply(note);
                    }
                }

                if let Some((note_idx, sub_idx, new_text)) = commit_phoneme_edit {
                    if !new_text.is_empty() && note_idx < notes.len() {
                        on_before_change();
                        let note = &mut notes[note_idx];
                        let cached_count =
                            state.note_phonemes_cache.get(note_idx).map_or(0, Vec::len);
                        apply_phoneme_alias_edit(note, sub_idx, &new_text, cached_count);

                        state.phoneme_cache_hash = 0;
                        state.note_phonemes_cache.clear();
                        state.phoneme_cache.clear();
                        on_note_changed();
                    }
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::{apply_phoneme_alias_edit, cached_subphonemes, explicit_phoneme_parts};
    use crate::gui::piano_roll::state::CachedPhoneme;
    use crate::project::model::UNote;

    #[test]
    fn editing_generated_phoneme_adds_indexed_override_without_rewriting_lyric() {
        let mut note = UNote::new("か", "C4", 0.0, 500.0);
        note.phoneme_overrides
            .push(crate::project::model::UPhonemeOverride {
                index: 1,
                volume: Some(125.0),
                ..Default::default()
            });

        apply_phoneme_alias_edit(&mut note, 0, "e か", 2);

        assert_eq!(note.lyric, "か");
        assert_eq!(note.phoneme_overrides.len(), 2);
        assert_eq!(note.phoneme_overrides[0].index, 1);
        assert_eq!(note.phoneme_overrides[0].volume, Some(125.0));
        assert_eq!(note.phoneme_overrides[1].index, 0);
        assert_eq!(note.phoneme_overrides[1].phoneme.as_deref(), Some("e か"));
    }

    #[test]
    fn editing_explicit_phoneme_keeps_segmented_lyric_editing() {
        let mut note = UNote::new("a.か", "C4", 0.0, 500.0);
        apply_phoneme_alias_edit(&mut note, 1, "e か", 2);
        assert_eq!(note.lyric, "a.e か");
        assert!(note.phoneme_overrides.is_empty());
    }

    #[test]
    fn cached_phoneme_geometry_preserves_offsets_gaps_and_overlaps() {
        let phones = [
            CachedPhoneme {
                alias: "VC".into(),
                relative_position_ms: -35.0,
                duration_ms: 35.0,
                ..Default::default()
            },
            CachedPhoneme {
                alias: "CV".into(),
                relative_position_ms: 0.0,
                duration_ms: 90.0,
                ..Default::default()
            },
            CachedPhoneme {
                alias: "tail".into(),
                relative_position_ms: 110.0,
                duration_ms: 20.0,
                ..Default::default()
            },
        ];

        let geometry = cached_subphonemes(&phones);
        assert_eq!(geometry[0], ("VC".into(), -35.0, 35.0));
        assert_eq!(geometry[1], ("CV".into(), 0.0, 90.0));
        assert_eq!(geometry[2], ("tail".into(), 110.0, 20.0));
    }

    #[test]
    fn only_explicitly_divided_lyrics_are_manual_parts() {
        assert_eq!(explicit_phoneme_parts("a; VC; CV"), ["a", "VC", "CV"]);
        assert_eq!(explicit_phoneme_parts("VC"), ["VC"]);
    }

    #[test]
    fn consonant_timing_drag_stretches_and_clamps_within_note_duration() {
        let mut note = UNote::new("ka", "C4", 0.0, 400.0);
        let (base_ms, initial_active_ms) = super::resolved_consonant_timing_ms(&note, 80.0);
        assert!((base_ms - 80.0).abs() < 1e-6);
        assert!((initial_active_ms - 80.0).abs() < 1e-6);

        // Dragging left to -45ms stretches the consonant from 80ms to 125ms.
        let stretched_ms = super::apply_consonant_timing_drag(&mut note, 80.0, 0.0, -45.0);
        assert!((stretched_ms - 125.0).abs() < 1e-6);
        assert!((note.expressions.consonant_timing_offset_ms - -45.0).abs() < 1e-6);

        // Dragging right shortens it and clamps the active length to 5ms.
        let compressed_ms = super::apply_consonant_timing_drag(&mut note, 80.0, -45.0, 300.0);
        assert!((compressed_ms - 5.0).abs() < 1e-6);
        assert!((note.expressions.consonant_timing_offset_ms - 75.0).abs() < 1e-6);

        // Dragging left beyond the note end clamps to 92% of note duration (368ms).
        let max_ms = super::apply_consonant_timing_drag(&mut note, 80.0, 0.0, -500.0);
        assert!((max_ms - 368.0).abs() < 1e-6);
        assert!((note.expressions.consonant_timing_offset_ms - -288.0).abs() < 1e-6);
    }
}
