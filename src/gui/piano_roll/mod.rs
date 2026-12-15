pub mod annotations;
pub(crate) mod batch_tools;
mod context_menu;
#[cfg(test)]
mod interaction_tests;
pub(crate) mod minimap;
pub(crate) use minimap::TimelinePlaybackStatus;
mod navigation;
mod note_properties;
mod parameter_drawer;
mod phoneme_cache;
mod pitch_engine;
mod processed_waveform;
mod ruler;
mod vibrato_button;
use crate::dsp::pitch::{midi_to_freq, midi_to_note_name};
use crate::dsp::pitch_bend::PitchBendSolver;
use crate::gui::phoneme_palette::PhonemePaletteState;
use crate::gui::types::{AutoScrollMode, EditTool, GridSnapOption, PitchSubTool};
use crate::oto::Voicebank;
use crate::project::model::{UNote, UPitchBendPoint, UProjectMarker, UProjectSection, UVoicePart};
use eframe::egui::{self, Color32, Key, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
#[cfg(test)]
use pitch_engine::append_base_pitch_segment;
use pitch_engine::PendingPitchHandle;

fn piano_roll_owns_pointer(ctx: &egui::Context, layer_id: egui::LayerId, pos: Pos2) -> bool {
    ctx.layer_id_at(pos) == Some(layer_id)
}

use std::collections::HashSet;
pub mod grid;
pub mod state;
pub use grid::*;
pub use state::*;

use crate::gui::theme::ThemeConfig;

pub(crate) fn draw_piano_roll(
    ui: &mut egui::Ui,
    notes: &mut crate::project::SharedVec<UNote>,
    timbre_curve: Option<&mut crate::project::SharedVec<crate::project::model::UTimbrePoint>>,
    secondary_parts: &[&UVoicePart],
    active_part_position_ms: f64,
    markers: &[UProjectMarker],
    sections: &[UProjectSection],
    project_annotations: &mut crate::project::SharedVec<
        crate::project::model::UPianoRollAnnotation,
    >,
    state: &mut PianoRollState,
    theme: &ThemeConfig,
    voicebank: Option<&Voicebank>,
    phoneme_state: &mut PhonemePaletteState,
    snap_option: GridSnapOption,
    bpm: f64,
    time_signature_numerator: u8,
    time_signature_denominator: u8,
    phonemizer_mode: crate::phonemizer::PhonemizerMode,
    diffsinger: Option<(
        &crate::voicebank::diffsinger::DiffSingerBank,
        &str,
        crate::voicebank::diffsinger::DiffSingerPhonemizer,
        &str,
    )>,
    lang: crate::config::AppLanguage,
    playback: minimap::TimelinePlaybackStatus<'_>,
    selected_resampler: &str,
    on_preview_freq: &mut dyn FnMut(f64),
    on_before_change: &mut dyn FnMut(),
    on_note_changed: &mut dyn FnMut(),
    on_playhead_scrubbed: &mut dyn FnMut(f64),
) {
    let piano_roll_layer_id = ui.layer_id();
    let was_editing_lyric = state.editing_lyric_index.is_some();
    let key_count = (state.max_midi - state.min_midi + 1) as usize;
    let ruler_height = 28.0f32;
    let _param_drawer_height = if state.show_parameters_drawer {
        state.drawer_height
    } else {
        0.0f32
    };
    let is_narrow_screen = ui.available_width() < 720.0;
    let touch_first = crate::gui::touch_first_layout(ui.ctx());
    let animation_policy = crate::gui::animation::AnimationPolicy {
        enabled: state.ui_animations_enabled,
        reduce_motion: state.ui_reduce_motion,
        speed: state.ui_animation_speed,
        frame_time_ema_ms: if state.animation_quality_reduced {
            24.0
        } else {
            16.0
        },
    };
    let animation_time = ui.input(|input| input.time) as f32;
    let playback_phase =
        (animation_time * std::f32::consts::TAU * 0.9 * animation_policy.visual_speed()).sin();
    let playback_pulse =
        if state.is_playing && animation_policy.enabled && !animation_policy.reduce_motion {
            0.5 + 0.5 * animation_policy.pulse_amplitude() * playback_phase
        } else {
            0.0
        };
    if state.is_playing {
        ui.ctx().request_repaint();
    }
    let keyboard_width = if is_narrow_screen { 44.0f32 } else { 62.0f32 };
    let navigation = navigation::update(ui, state, ruler_height, keyboard_width);
    let is_mod_zoom = navigation.is_mod_zoom;
    let is_pinch_zoom = navigation.is_pinch_zoom;
    let is_middle_panning = navigation.is_middle_panning;

    navigation::update_playhead_scroll(ui, state, keyboard_width);

    let timeline_scroll_x = state.horizontal_scroll_offset;
    let max_note_end_ms = notes
        .iter()
        .chain(
            state
                .batch_tools
                .preview
                .iter()
                .flat_map(|preview| preview.result.iter()),
        )
        .map(|note| note.position_ms + note.duration_ms)
        .fold(0.0f64, f64::max);
    let total_canvas_ms = (max_note_end_ms + 30_000.0).max(60_000.0);

    phoneme_cache::draw(
        notes.as_slice(),
        state,
        voicebank,
        phonemizer_mode,
        diffsinger,
    );

    // Update active playback sounding keys
    state.active_sounding_keys.clear();
    if state.is_playing {
        for n in notes.iter() {
            if state.playhead_ms >= n.position_ms
                && state.playhead_ms <= n.position_ms + n.duration_ms
            {
                state.active_sounding_keys.insert(n.midi_key());
            }
        }
    }

    minimap::draw(
        ui,
        notes.as_slice(),
        state,
        theme,
        keyboard_width,
        timeline_scroll_x,
        total_canvas_ms,
        playback,
        on_playhead_scrubbed,
    );

    let ruler_rect = ruler::draw(
        ui,
        state,
        theme,
        markers,
        sections,
        ruler_height,
        keyboard_width,
        timeline_scroll_x,
        total_canvas_ms,
        snap_option,
        bpm,
        time_signature_numerator,
        time_signature_denominator,
        lang,
        on_playhead_scrubbed,
    );

    crate::gui::phoneme_ruler::draw_phoneme_ruler(
        ui,
        theme,
        state,
        notes,
        voicebank,
        diffsinger.is_some(),
        ruler_rect,
        keyboard_width,
        timeline_scroll_x,
        bpm,
        on_before_change,
        on_note_changed,
    );

    parameter_drawer::draw(
        ui,
        notes,
        timbre_curve,
        state,
        keyboard_width,
        timeline_scroll_x,
        on_before_change,
        theme,
        ruler_rect,
        bpm,
        time_signature_numerator,
        time_signature_denominator,
        lang,
        voicebank,
        selected_resampler,
        on_note_changed,
    );

    navigation::update_pitch_follow(
        ui,
        state,
        notes.as_slice(),
        ui.available_height().max(100.0),
        bpm,
    );

    let grid_width = (keyboard_width as f64 + total_canvas_ms * state.px_per_ms as f64) as f32;
    let grid_width = grid_width.max(3000.0);
    let grid_height = key_count as f32 * state.row_height;

    // Touch-first layouts use drag-to-scroll; native desktop keeps the primary
    // drag gesture available for direct note editing, even in a small window.
    let compact_view = crate::gui::touch_first_layout(ui.ctx());
    let mut scroll_area = egui::ScrollArea::both()
        .id_salt("piano_roll_scroll")
        .auto_shrink([false, false])
        .enable_scrolling(!is_mod_zoom && !is_pinch_zoom)
        .drag_to_scroll(compact_view);

    if !state.initial_scrolled {
        let (first_note_pos, target_midi) = if let Some(first) = notes.iter().min_by(|a, b| {
            a.position_ms
                .partial_cmp(&b.position_ms)
                .unwrap_or(std::cmp::Ordering::Equal)
        }) {
            (first.position_ms, first.midi_key())
        } else {
            (0.0, 60)
        };

        let row_idx = (state.max_midi.saturating_sub(target_midi)) as f32;
        let target_y = (row_idx * state.row_height - 180.0).max(0.0);
        let target_x = ((first_note_pos * state.px_per_ms as f64) as f32 - 100.0).max(0.0);

        state.vertical_scroll_offset = target_y;
        state.horizontal_scroll_offset = target_x;
        scroll_area = scroll_area
            .vertical_scroll_offset(state.vertical_scroll_offset)
            .horizontal_scroll_offset(state.horizontal_scroll_offset);
        state.initial_scrolled = true;
    }

    let is_primary_down = ui.input(|i| i.pointer.primary_down());
    let latest_pointer = ui
        .input(|i| i.pointer.latest_pos().or(i.pointer.hover_pos()))
        .filter(|pos| piano_roll_owns_pointer(ui.ctx(), piano_roll_layer_id, *pos));
    let is_dragging = (state.marquee_start.is_some()
        || (state.dragging_note_idx.is_some() && state.note_drag_has_moved))
        && is_primary_down;

    if is_dragging && !state.is_middle_panning {
        if let Some(pos) = latest_pointer {
            let avail_rect = ui.available_rect_before_wrap();
            let left_edge = avail_rect.min.x + keyboard_width + 45.0;
            let right_edge = avail_rect.max.x - 45.0;

            if pos.x > right_edge {
                let dist = (pos.x - right_edge).max(0.0);
                let delta = (dist / 35.0).clamp(0.2, 5.0) * 18.0;
                let max_offset = (grid_width - (avail_rect.width() - keyboard_width)).max(0.0);
                state.horizontal_scroll_offset =
                    (state.horizontal_scroll_offset + delta).min(max_offset);
                state.is_edge_autoscrolling = true;
                ui.ctx().request_repaint();
            } else if pos.x < left_edge {
                let dist = (left_edge - pos.x).max(0.0);
                let delta = (dist / 35.0).clamp(0.2, 5.0) * 18.0;
                state.horizontal_scroll_offset = (state.horizontal_scroll_offset - delta).max(0.0);
                state.is_edge_autoscrolling = true;
                ui.ctx().request_repaint();
            }
        }
    }

    if state.is_playing
        && state.auto_scroll_mode != AutoScrollMode::Off
        && !state.horizontal_follow_user_override
        && state.minimap_drag_scroll_origin.is_none()
    {
        scroll_area = scroll_area.horizontal_scroll_offset(state.horizontal_scroll_offset);
    }
    if state.is_playing && state.vertical_pitch_follow && !state.vertical_follow_user_override {
        scroll_area = scroll_area.vertical_scroll_offset(state.vertical_scroll_offset);
    }

    if is_mod_zoom
        || is_pinch_zoom
        || state.is_scrubbing_ruler
        || is_middle_panning
        || state.is_edge_autoscrolling
        || is_dragging
        || state.minimap_navigation_active
        || state.minimap_drag_scroll_origin.is_some()
    {
        scroll_area = scroll_area
            .horizontal_scroll_offset(state.horizontal_scroll_offset)
            .vertical_scroll_offset(state.vertical_scroll_offset);
    }

    let scroll_output = scroll_area.show(ui, |ui| {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(grid_width, grid_height), Sense::click_and_drag());

        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, Rounding::ZERO, theme.bg_canvas_c32());

        let grid_start_y = rect.min.y;
        let grid_end_y = rect.max.y;

        let visible_clip = ui.clip_rect();
        let first_visible_key = (((visible_clip.min.y - grid_start_y) / state.row_height).floor()
            as isize)
            .max(0) as usize;
        let last_visible_key = (((visible_clip.max.y - grid_start_y) / state.row_height).ceil()
            as isize)
            .clamp(0, key_count as isize) as usize;

        for key_idx in first_visible_key..last_visible_key {
            let midi = state.max_midi - key_idx as u8;
            let y_top = grid_start_y + key_idx as f32 * state.row_height;
            let y_bottom = y_top + state.row_height;

            let is_black_key = matches!(midi % 12, 1 | 3 | 6 | 8 | 10);
            let in_scale = state.active_scale.is_in_scale(state.scale_root_key, midi);
            let is_tonic = state.active_scale
                != crate::gui::piano_roll::state::MusicalScale::Chromatic
                && state.active_scale.is_tonic(state.scale_root_key, midi);

            let row_color = if is_black_key {
                theme.bg_row_black_key_c32()
            } else {
                theme.bg_row_white_key_c32()
            };

            let row_x_min = rect.min.x + keyboard_width;
            let row_x_max = rect.max.x;

            if row_x_min < row_x_max {
                let row_rect =
                    Rect::from_min_max(Pos2::new(row_x_min, y_top), Pos2::new(row_x_max, y_bottom));
                painter.rect_filled(row_rect, Rounding::ZERO, row_color);

                // Scale Assistant background tint
                if state.active_scale != crate::gui::piano_roll::state::MusicalScale::Chromatic {
                    if !in_scale {
                        painter.rect_filled(
                            row_rect,
                            Rounding::ZERO,
                            theme.scale_out_of_key_tint(),
                        );
                    } else if is_tonic {
                        painter.rect_filled(row_rect, Rounding::ZERO, theme.scale_tonic_tint());
                    } else {
                        painter.rect_filled(row_rect, Rounding::ZERO, theme.scale_in_key_tint());
                    }
                }

                painter.line_segment(
                    [
                        Pos2::new(row_x_min, y_bottom),
                        Pos2::new(row_x_max, y_bottom),
                    ],
                    Stroke::new(
                        if is_tonic { 1.0_f32 } else { 0.5_f32 },
                        if is_tonic {
                            theme.accent_c32()
                        } else {
                            theme.grid_line_sub_c32()
                        },
                    ),
                );
            }
        }

        grid::draw_timeline_grid(
            &painter,
            state,
            theme,
            rect,
            visible_clip,
            keyboard_width,
            grid_start_y,
            grid_end_y,
            total_canvas_ms,
            bpm,
            time_signature_numerator,
            time_signature_denominator,
            snap_option,
        );

        // Secondary tracks are a non-interactive, translucent reference layer.
        // Draw them after the grid and before the active notes so edits and
        // selection remain unambiguous.
        let ghost_fill = theme.c32_alpha(theme.semantic.info, 0.20);
        let ghost_stroke = theme.c32_alpha(theme.semantic.info, 0.48);
        let timeline_left = rect.min.x + keyboard_width;
        let extended_clip = visible_clip.expand2(Vec2::new(24.0, 2.0));
        for part in secondary_parts {
            let part_offset_ms = part.position_ms - active_part_position_ms;
            for note in &part.notes {
                let midi = note.midi_key();
                if midi < state.min_midi
                    || midi > state.max_midi
                    || !note.position_ms.is_finite()
                    || !note.duration_ms.is_finite()
                    || note.duration_ms <= 0.0
                {
                    continue;
                }

                let x_start = timeline_left
                    + ((part_offset_ms + note.position_ms) * state.px_per_ms as f64) as f32;
                let x_end = x_start + (note.duration_ms * state.px_per_ms as f64) as f32;
                let key_idx = (state.max_midi - midi) as f32;
                let y_top = grid_start_y + key_idx * state.row_height + 2.0;
                let y_bottom = y_top + state.row_height - 4.0;
                let note_rect =
                    Rect::from_min_max(Pos2::new(x_start, y_top), Pos2::new(x_end, y_bottom));

                if !note_rect.is_positive() || !note_rect.intersects(extended_clip) {
                    continue;
                }
                painter.rect_filled(note_rect, Rounding::same(3.0), ghost_fill);
                painter.rect_stroke(
                    note_rect,
                    Rounding::same(3.0),
                    Stroke::new(0.8_f32, ghost_stroke),
                );
            }
        }

        let mut note_to_delete: Option<usize> = None;
        let mut note_to_slice: Option<(usize, f64)> = None;
        let mut commit_lyric_edit: Option<(usize, String, Option<usize>)> = None;
        let mut pending_lyric_edit: Option<(usize, Rect, f32, f32)> = None;

        let note_info: Vec<(u8, f64, f64, f64)> = notes
            .iter()
            .map(|n| {
                let first_t = n
                    .pitch_bend
                    .points
                    .first()
                    .map(|p| p.time_offset_ms)
                    .unwrap_or_else(|| n.pitch_bend.portamento_start_ms.clamp(-2000.0, 2000.0));
                (n.midi_key(), n.position_ms, n.duration_ms, first_t)
            })
            .collect();

        let vibrato_buttons: Vec<_> = notes
            .iter()
            .enumerate()
            .filter(|(index, note)| {
                note.midi_key() >= state.min_midi
                    && note.midi_key() <= state.max_midi
                    && state.editing_lyric_index != Some(*index)
            })
            .map(|(index, note)| {
                (
                    index,
                    vibrato_button::rect(
                        note,
                        state,
                        Pos2::new(rect.min.x + keyboard_width, grid_start_y),
                    ),
                )
            })
            .filter(|(_, button)| {
                visible_clip.contains_rect(*button)
                    && button.left() >= visible_clip.left() + keyboard_width
            })
            .collect();
        let pointer = ui.input(|i| i.pointer.interact_pos()).filter(|pos| {
            response.hovered() && piano_roll_owns_pointer(ui.ctx(), piano_roll_layer_id, *pos)
        });
        let vibrato_interaction = ui.memory(|memory| memory.any_popup_open())
            || pointer
                .is_some_and(|pos| vibrato_buttons.iter().any(|(_, rect)| rect.contains(pos)));
        let mouse_interact_pos =
            pointer.filter(|_| !vibrato_interaction && !state.is_dragging_in_drawer);
        let mut interacted_with_note_or_ui = vibrato_interaction;
        let mut pending_lyric_tags: Vec<(Rect, Color32, String, Color32, bool, Rect)> = Vec::new();
        let mut pending_phoneme_badges: Vec<(Rect, String, bool, Rect, bool)> = Vec::new();
        let mut pending_mode_badges: Vec<(Rect, String)> = Vec::new();

        let mut pending_pitch_handles: Vec<PendingPitchHandle> = Vec::new();
        let mut pending_envelope_set: Option<(usize, usize, f64, f64, f64)> = None;
        let mut pending_envelope_reset: Option<(usize, usize)> = None;
        let mut pending_consonant_reset: Option<usize> = None;

        for (idx, note) in notes.iter().enumerate() {
            let note_midi = note.midi_key();
            if note_midi < state.min_midi || note_midi > state.max_midi {
                continue;
            }

            let key_idx = (state.max_midi - note_midi) as f32;
            let y_top = grid_start_y + key_idx * state.row_height + 1.0;
            let y_bottom = y_top + state.row_height - 2.0;
            let y_center = (y_top + y_bottom) * 0.5;

            let x_start =
                rect.min.x + keyboard_width + (note.position_ms * state.px_per_ms as f64) as f32;
            let x_end = x_start + (note.duration_ms * state.px_per_ms as f64) as f32;

            let note_rect =
                Rect::from_min_max(Pos2::new(x_start, y_top), Pos2::new(x_end, y_bottom));

            let extended_clip = visible_clip.expand2(Vec2::new(300.0, 40.0));
            if !note_rect.intersects(extended_clip) {
                continue;
            }

            let is_selected = state.selected_note_index == Some(idx)
                || state.selected_note_indices.contains(&idx);
            let is_editing_lyric = state.editing_lyric_index == Some(idx);
            let is_active_playback = state.is_playing
                && state.playhead_ms >= note.position_ms
                && state.playhead_ms <= note.position_ms + note.duration_ms;

            let regular = theme.note_fill_c32();
            // Use the same selected-note color exposed by the theme editor.
            // Previously this accidentally pointed back to `regular`, making
            // the selected-note color appear to have no effect in the Piano Roll.
            let selected = theme.note_selected_fill_c32();
            let note_color = if is_selected { selected } else { regular };
            let flat_rounding = theme.note_rounding();

            let note_progress = if is_active_playback {
                ((state.playhead_ms - note.position_ms) / note.duration_ms.max(1.0)).clamp(0.0, 1.0)
                    as f32
            } else {
                0.0
            };

            // Keep the full interaction rectangle while giving the note a little
            // breathing room above and below its fine outline.
            let body_rect = note_rect.shrink2(Vec2::new(
                0.0,
                (state.row_height * 0.08).min(2.0),
            ));
            let mut note_stroke = theme.note_stroke(is_selected);
            note_stroke.width = (note_stroke.width * 0.75).max(0.5);
            painter.rect_filled(body_rect, flat_rounding, note_color);
            painter.rect_stroke(body_rect, flat_rounding, note_stroke);

            if is_selected || is_active_playback {
                let accent_w = 1.25_f32.min(body_rect.width());
                let accent_rect = Rect::from_min_max(
                    body_rect.min,
                    Pos2::new(body_rect.min.x + accent_w, body_rect.max.y),
                );
                let accent_color = if is_active_playback {
                    theme.playhead_c32()
                } else {
                    theme.note_selected_stroke_c32()
                };
                painter.with_clip_rect(body_rect).rect_filled(
                    accent_rect,
                    Rounding::ZERO,
                    accent_color,
                );
            }

            if is_active_playback {
                let sweep_x = x_start + note_rect.width() * note_progress;
                let played_rect =
                    Rect::from_min_max(Pos2::new(x_start, y_top), Pos2::new(sweep_x, y_bottom));
                let sweep_painter = painter.with_clip_rect(body_rect);
                sweep_painter.rect_filled(
                    played_rect,
                    Rounding::ZERO,
                    theme.c32_alpha(theme.playhead_color, 0.16),
                );
                sweep_painter.line_segment(
                    [Pos2::new(sweep_x, y_top), Pos2::new(sweep_x, y_bottom)],
                    Stroke::new(1.2_f32, theme.c32_alpha(theme.playhead_color, 0.85)),
                );
            }

            let oto_consonant = state.oto_consonant_cache.get(idx).copied().unwrap_or(0.0);
            let (base_consonant_ms, active_consonant_ms) =
                crate::gui::phoneme_ruler::resolved_consonant_timing_ms(note, oto_consonant);
            let note_consonant_x = if active_consonant_ms > 0.0 && note_rect.width() >= 24.0 {
                let raw_cx = x_start + (active_consonant_ms * state.px_per_ms as f64) as f32;
                Some(raw_cx.clamp(x_start + 8.5, x_end - 8.5))
            } else {
                None
            };
            if let Some(cx) = note_consonant_x {
                let c_zone =
                    Rect::from_min_max(Pos2::new(x_start, y_top + 1.0), Pos2::new(cx, y_bottom - 1.0));
                painter.with_clip_rect(body_rect).rect_filled(
                    c_zone,
                    Rounding::ZERO,
                    theme.c32_alpha(theme.bg_header, if is_selected { 0.24 } else { 0.14 }),
                );
                let base_cx = (x_start
                    + (base_consonant_ms * state.px_per_ms as f64) as f32)
                    .clamp(x_start + 8.5, x_end - 8.5);
                if (base_cx - cx).abs() > 1.0 {
                    painter.with_clip_rect(body_rect).line_segment(
                        [Pos2::new(base_cx, y_top + 2.0), Pos2::new(base_cx, y_bottom - 2.0)],
                        Stroke::new(1.0_f32, theme.text_muted_c32().linear_multiply(0.75)),
                    );
                    let adjustment_color = if active_consonant_ms < base_consonant_ms {
                        ui.visuals().warn_fg_color
                    } else {
                        theme.accent_c32()
                    };
                    let delta_rect = Rect::from_min_max(
                        Pos2::new(base_cx.min(cx), y_top + 1.0),
                        Pos2::new(base_cx.max(cx), y_bottom - 1.0),
                    );
                    painter.with_clip_rect(body_rect).rect_filled(
                        delta_rect,
                        Rounding::ZERO,
                        adjustment_color.linear_multiply(0.22),
                    );
                }
                let is_dragging_c = state
                    .dragging_note_consonant
                    .is_some_and(|(d_idx, _, _, _)| d_idx == idx);
                let is_hover_c = (state.active_tool == EditTool::Pointer
                    || state.active_tool == EditTool::Pencil)
                    && !is_editing_lyric
                    && mouse_interact_pos.is_some_and(|mpos| {
                        visible_clip.contains(mpos)
                            && note_rect.contains(mpos)
                            && (mpos.x - cx).abs() <= 5.5
                            && mpos.x > x_start + 8.0
                            && mpos.x < x_end - 8.0
                    });
                let c_active = is_hover_c || is_dragging_c;
                let c_color = if c_active {
                    theme.accent_c32()
                } else if note.expressions.consonant_timing_offset_ms.abs() > 0.5 {
                    theme.c32_alpha(theme.accent_color, 0.82)
                } else {
                    theme.c32_alpha(theme.note_stroke, if is_selected { 0.58 } else { 0.32 })
                };
                painter.line_segment(
                    [Pos2::new(cx, y_top + 1.0), Pos2::new(cx, y_bottom - 1.0)],
                    Stroke::new(if c_active { 2.2_f32 } else { 1.1_f32 }, c_color),
                );
                if c_active {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    painter.circle_filled(Pos2::new(cx, y_center), 3.2, c_color);
                    let tip = if lang == crate::AppLanguage::EnUs {
                        format!(
                            "Consonant: {:.0}ms | base {:.0}ms | change {:+.0}ms ({})",
                            active_consonant_ms,
                            base_consonant_ms,
                            note.expressions.consonant_timing_offset_ms,
                            if note.expressions.consonant_timing_offset_ms < 0.0 {
                                "extends"
                            } else if note.expressions.consonant_timing_offset_ms > 0.0 {
                                "shortens"
                            } else {
                                "default"
                            }
                        )
                    } else {
                        format!(
                            "Consoante: {:.0}ms | base {:.0}ms | ajuste {:+.0}ms ({})",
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
                        )
                    };
                    let tip_shape = painter.layout_no_wrap(
                        tip,
                        egui::FontId::proportional(9.5),
                        theme.text_primary_c32(),
                    );
                    let tip_rect = Rect::from_center_size(
                        Pos2::new(cx, (y_top - 10.0).max(grid_start_y + 8.0)),
                        Vec2::new(tip_shape.size().x + 10.0, 15.0),
                    );
                    painter.rect_filled(
                        tip_rect,
                        Rounding::same(3.0),
                        theme.c32_alpha(theme.bg_panel, 0.94),
                    );
                    painter.rect_stroke(
                        tip_rect,
                        Rounding::same(3.0),
                        Stroke::new(1.0_f32, c_color),
                    );
                    painter.galley(
                        Pos2::new(
                            tip_rect.center().x - tip_shape.size().x * 0.5,
                            tip_rect.center().y - tip_shape.size().y * 0.5,
                        ),
                        tip_shape,
                        theme.text_primary_c32(),
                    );
                }
            }

            if let Some(ref dragged_alias) = phoneme_state.dragged_phoneme {
                if let Some(mpos) = mouse_interact_pos {
                    if note_rect.contains(mpos) {
                        painter.rect_stroke(
                            note_rect,
                            theme.note_rounding(),
                            Stroke::new(2.5_f32, theme.accent_c32()),
                        );

                        if !ui.input(|i| i.pointer.primary_down()) {
                            commit_lyric_edit = Some((idx, dragged_alias.clone(), None));
                            phoneme_state.dragged_phoneme = None;
                        }
                    }
                }
            }

            if is_editing_lyric {
                let edit_rect = Rect::from_min_size(
                    Pos2::new(x_start + 1.0, y_top + 1.0),
                    Vec2::new((note_rect.width() - 2.0).max(95.0), state.row_height - 2.0),
                );
                pending_lyric_edit = Some((idx, edit_rect, x_start, y_bottom));
            } else {
                let pill_rect = Rect::from_min_size(
                    Pos2::new(x_start + 4.0, y_top + 3.0),
                    Vec2::new(
                        (note.lyric.len() as f32 * 8.0 + 12.0).min(note_rect.width() - 8.0),
                        state.row_height - 10.0,
                    ),
                );
                let pill_bg = theme.c32_alpha(theme.bg_panel, 0.42);

                // Keep the lyric color theme-controlled. A fixed dark color
                // made labels unreadable on dark themes and made the theme
                // editor's text controls appear to do nothing.
                let text_color = theme.note_lyric_color(is_selected);

                pending_lyric_tags.push((
                    pill_rect,
                    pill_bg,
                    note.lyric.clone(),
                    text_color,
                    is_selected,
                    note_rect,
                ));
            }

            let lyric_trimmed = note.lyric.trim();
            if let Some(mode) = note.phonemizer_override.as_deref() {
                let badge_label = crate::phonemizer::PhonemizerMode::from_name(mode)
                    .map(|mode| mode.info().name.to_string())
                    .unwrap_or_else(|| mode.to_string());
                let badge_rect = Rect::from_min_size(
                    // Keep the phonemizer marker in the lane below the note.
                    // The alias remains the only content inside the note body,
                    // so choosing a per-note phonemizer cannot cover it.
                    Pos2::new(x_start + 4.0, y_bottom + 2.0),
                    Vec2::new(18.0, 11.0),
                );
                pending_mode_badges.push((badge_rect, badge_label));
            }
            if lyric_trimmed != "+" && !lyric_trimmed.starts_with("+ ") {
                if let Some(phoneme) = state.phoneme_cache.get(idx) {
                    if !phoneme.is_empty() && phoneme != lyric_trimmed {
                        let note_width = note_rect.width();
                        if note_width >= 16.0 {
                            let tag_w = (phoneme.len() as f32 * 7.0 + 8.0).max(18.0);
                            let pill_w = tag_w.min(note_width.max(22.0));
                            let pill_rect = Rect::from_min_size(
                                Pos2::new(x_start + 2.0, y_top - 15.0),
                                Vec2::new(pill_w, 13.0),
                            );
                            pending_phoneme_badges.push((
                                pill_rect,
                                phoneme.clone(),
                                true,
                                note_rect,
                                is_selected,
                            ));
                        } else {
                            let marker_rect = Rect::from_center_size(
                                Pos2::new(x_end - 4.0, y_center),
                                Vec2::splat(5.0),
                            );
                            pending_phoneme_badges.push((
                                marker_rect,
                                phoneme.clone(),
                                false,
                                note_rect,
                                is_selected,
                            ));
                        }
                    }
                }
            }

            let e = &note.envelope;
            if e.crossfade_ms > 0.0 {
                let crossfade_px = (e.crossfade_ms * state.px_per_ms as f64) as f32;
                let crossfade_left_x = (x_start - crossfade_px).max(rect.min.x + keyboard_width);
                let crossfade_right_x =
                    (x_start + crossfade_px.min((x_end - x_start) * 0.8)).min(x_end);

                let crossfade_rect = Rect::from_min_max(
                    Pos2::new(crossfade_left_x, y_top),
                    Pos2::new(crossfade_right_x, y_bottom),
                );
                painter.rect_filled(
                    crossfade_rect,
                    Rounding::same(2.0),
                    theme.c32_alpha(
                        theme.note_stroke,
                        (if is_selected { 0.18 } else { 0.10 })
                            + playback_pulse * if is_selected { 0.08 } else { 0.04 },
                    ),
                );
                let cross_color = theme.c32_alpha(
                    theme.note_stroke,
                    (if is_selected { 0.72 } else { 0.48 })
                        + playback_pulse * if is_selected { 0.10 } else { 0.06 },
                );
                painter.line_segment(
                    [
                        Pos2::new(crossfade_left_x, y_bottom),
                        Pos2::new(crossfade_right_x, y_top),
                    ],
                    Stroke::new(1.4_f32, cross_color),
                );
                painter.line_segment(
                    [
                        Pos2::new(crossfade_left_x, y_top),
                        Pos2::new(crossfade_right_x, y_bottom),
                    ],
                    Stroke::new(1.4_f32, cross_color),
                );
                if is_selected && crossfade_right_x - crossfade_left_x > 20.0 {
                    painter.text(
                        Pos2::new(
                            (crossfade_left_x + x_start) * 0.5,
                            crossfade_rect.center().y,
                        ),
                        egui::Align2::CENTER_CENTER,
                        format!("ovl {:.0}ms", e.crossfade_ms),
                        egui::FontId::proportional(8.5),
                        theme.text_muted_c32(),
                    );
                }
            }
            // --- OpenUtau-Style Smooth Volume Envelope & Point Controls ---
            let env_pts = e.get_effective_points(note.duration_ms);
            let mut env_screen_pts = Vec::with_capacity(5);
            for (t_ms, vol) in env_pts.iter() {
                let px_x = x_start + (*t_ms * state.px_per_ms as f64) as f32;
                let px_y = y_bottom - (*vol / 100.0).clamp(0.0, 2.0) as f32 * (y_bottom - y_top);
                env_screen_pts.push(Pos2::new(px_x, px_y));
            }

            // High-density smooth cosine-interpolated curve for silky visual curve
            let visual_curve = e.generate_visual_curve(note.duration_ms, 12);
            let mut curve_screen_pts = Vec::with_capacity(visual_curve.len());
            for (t_ms, vol) in &visual_curve {
                let px_x = x_start + (*t_ms * state.px_per_ms as f64) as f32;
                let px_y = y_bottom - (*vol / 100.0).clamp(0.0, 2.0) as f32 * (y_bottom - y_top);
                curve_screen_pts.push(Pos2::new(px_x, px_y));
            }

            if state.show_envelope_handles {
                // 100% (0 dB) Nominal Reference Guide
                let ref_100_y = y_top;
                painter.line_segment(
                    [Pos2::new(x_start, ref_100_y), Pos2::new(x_end, ref_100_y)],
                    Stroke::new(0.8_f32, theme.note_stroke_c32().linear_multiply(0.22)),
                );

                // Translucent filled area under the curve
                let fill_color = if is_selected {
                    theme.c32_alpha(theme.note_stroke, 0.10)
                } else {
                    theme.c32_alpha(theme.note_stroke, 0.07)
                };

                let mut poly_pts = Vec::with_capacity(curve_screen_pts.len() + 2);
                poly_pts.push(Pos2::new(x_start, y_bottom));
                for pt in &curve_screen_pts {
                    poly_pts.push(*pt);
                }
                let last_x = curve_screen_pts.last().map(|p| p.x).unwrap_or(x_end);
                poly_pts.push(Pos2::new(last_x, y_bottom));

                if poly_pts.len() >= 3 {
                    painter.add(egui::Shape::convex_polygon(
                        poly_pts,
                        fill_color,
                        Stroke::NONE,
                    ));
                }

                // One continuous fine path keeps joins smooth at every sample.
                let env_color = if is_selected {
                    theme.c32_alpha(theme.note_stroke, 0.62 + playback_pulse * 0.08)
                } else {
                    theme.c32_alpha(theme.note_stroke, 0.48 + playback_pulse * 0.05)
                };

                if curve_screen_pts.len() >= 2 {
                    painter.add(egui::Shape::line(
                        curve_screen_pts,
                        Stroke::new(if is_selected { 1.0_f32 } else { 0.85_f32 }, env_color),
                    ));
                }
            }

            if is_selected && state.show_envelope_handles {
                let handle_labels = [
                    "P1 (Ataque)",
                    "P2 (Pico)",
                    "P3 (Decaimento)",
                    "P4 (Sustentação)",
                    "P5 (Soltura)",
                ];
                let handle_descs = ["P1", "P2", "P3", "P4", "P5"];

                for (pt_i, pt) in env_screen_pts.iter().enumerate() {
                    let is_pt_hover = mouse_interact_pos
                        .is_some_and(|m| m.distance(*pt) <= if touch_first { 20.0 } else { 13.0 });
                    let is_pt_drag = state.dragging_envelope_pt == Some((idx, pt_i));
                    let radius = if is_pt_drag {
                        if touch_first {
                            9.0
                        } else {
                            7.0
                        }
                    } else if is_pt_hover {
                        if touch_first {
                            8.0
                        } else {
                            6.0
                        }
                    } else if touch_first {
                        5.0
                    } else {
                        3.5
                    };

                    let fill = if is_pt_drag {
                        theme.accent_c32()
                    } else if is_pt_hover {
                        theme.note_hover_c32()
                    } else {
                        theme.note_stroke_c32().linear_multiply(0.78)
                    };

                    painter.circle_filled(*pt, radius, fill);
                    painter.circle_stroke(
                        *pt,
                        radius,
                        Stroke::new(
                            1.4_f32,
                            if is_pt_drag {
                                theme.note_stroke_c32()
                            } else {
                                theme.bg_header_c32()
                            },
                        ),
                    );

                    if is_pt_hover || is_pt_drag {
                        let tag = handle_descs.get(pt_i).copied().unwrap_or("");
                        let name = handle_labels.get(pt_i).copied().unwrap_or("");
                        let (t_val, vol_val) = env_pts[pt_i];
                        let text = format!("{tag} [{name}]: {:.1}ms • {:.0}%", t_val, vol_val);
                        let label_pos = Pos2::new(pt.x, (pt.y - 16.0).max(y_top - 8.0));
                        let text_shape = painter.layout_no_wrap(
                            text,
                            egui::FontId::proportional(9.5),
                            theme.text_primary_c32(),
                        );
                        let pill_rect = Rect::from_center_size(
                            label_pos,
                            Vec2::new(text_shape.size().x + 10.0, 16.0),
                        );
                        painter.rect_filled(
                            pill_rect,
                            Rounding::same(4.0),
                            theme.c32_alpha(theme.bg_panel, 235.0 / 255.0),
                        );
                        painter.rect_stroke(
                            pill_rect,
                            Rounding::same(4.0),
                            Stroke::new(1.0_f32, theme.note_stroke_c32()),
                        );
                        painter.galley(
                            Pos2::new(
                                pill_rect.center().x - text_shape.size().x * 0.5,
                                pill_rect.center().y - text_shape.size().y * 0.5,
                            ),
                            text_shape,
                            theme.text_primary_c32(),
                        );
                    }
                }
            }

            let has_vibrato = note.vibrato.length_pct > 0.0 && note.vibrato.depth_cents > 0.0;
            let vib_start_t = if has_vibrato {
                note.duration_ms * (1.0 - (note.vibrato.length_pct / 100.0).clamp(0.0, 1.0))
            } else {
                f64::INFINITY
            };

            if has_vibrato && vib_start_t < note.duration_ms {
                let vib_px_start =
                    (x_start + (vib_start_t * state.px_per_ms as f64) as f32).max(x_start);
                let vib_px_end = x_end;
                if vib_px_end > vib_px_start {
                    let vib_rect = Rect::from_min_max(
                        Pos2::new(vib_px_start, y_top),
                        Pos2::new(vib_px_end, y_bottom),
                    );
                    painter.rect_filled(
                        vib_rect,
                        Rounding::same(4.0),
                        theme.c32_alpha(
                            theme.pitch_curve_color,
                            (if is_selected { 35.0 } else { 18.0 }) / 255.0,
                        ),
                    );
                }
            }

            let (previous_midi, is_adjacent) = if idx > 0 {
                let (prev_m, prev_pos, prev_dur, _) = note_info[idx - 1];
                let adj = (prev_pos + prev_dur - note.position_ms).abs() <= 1.0;
                (Some(prev_m), adj)
            } else {
                (None, false)
            };

            let pitch_curve =
                note.pitch_bend
                    .effective_points(previous_midi, note_midi, is_adjacent);

            let is_custom_pitch = !note.pitch_bend.points.is_empty();
            let show_pitch_anchors = state.active_tool == EditTool::PitchDraw
                && state.pitch_sub_tool == PitchSubTool::Freehand;
            if show_pitch_anchors {
                for (pt_idx, pt) in pitch_curve.iter().enumerate() {
                    let total_cents = pt.pitch_offset_cents + note.expressions.pitch_delta;
                    let px_x = x_start + (pt.time_offset_ms * state.px_per_ms as f64) as f32;
                    let px_y = y_center - (total_cents / 100.0) as f32 * state.row_height;
                    let pt_pos = Pos2::new(px_x, px_y);
                    if visible_clip.expand(50.0).contains(pt_pos) {
                        pending_pitch_handles.push(PendingPitchHandle {
                            note_idx: idx,
                            pt_idx,
                            pos: pt_pos,
                            cents: total_cents,
                            shape: pt.shape.clone(),
                            is_custom: is_custom_pitch,
                        });
                    }
                }
            }

            if let Some(mpos) = mouse_interact_pos {
                let resize_handle_right = Rect::from_min_max(
                    Pos2::new(x_end - 8.0, y_top),
                    Pos2::new(x_end + 4.0, y_bottom),
                );

                let resize_handle_left = Rect::from_min_max(
                    Pos2::new(x_start - 4.0, y_top),
                    Pos2::new(x_start + 8.0, y_bottom),
                );

                if visible_clip.contains(mpos)
                    && note_rect.contains(mpos)
                    && (state.active_tool == EditTool::Pointer
                        || state.active_tool == EditTool::Pencil)
                    && (resize_handle_left.contains(mpos) || resize_handle_right.contains(mpos))
                {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }

                // Pitch anchors have exclusive pointer ownership. Mark the
                // canvas as consumed before note selection/marquee handling
                // runs in this frame.
                let pitch_anchor_hit = state.active_tool == EditTool::PitchDraw
                    && pitch_curve.iter().any(|pt| {
                        let px_x = x_start + (pt.time_offset_ms * state.px_per_ms as f64) as f32;
                        let px_y = y_center
                            - ((pt.pitch_offset_cents + note.expressions.pitch_delta) / 100.0)
                                as f32
                                * state.row_height;
                        mpos.distance(Pos2::new(px_x, px_y))
                            <= if touch_first { 22.0 } else { 16.0 }
                    });
                if pitch_anchor_hit {
                    interacted_with_note_or_ui = true;
                }

                let is_drag_this_env = state
                    .dragging_envelope_pt
                    .is_some_and(|(d_idx, _)| d_idx == idx);

                let hovered_env_pt =
                    if (is_selected || is_drag_this_env) && state.show_envelope_handles {
                        env_screen_pts.iter().position(|pt| {
                            mpos.distance(*pt) <= if touch_first { 21.0 } else { 14.0 }
                        })
                    } else {
                        None
                    };

                let is_over_envelope_handle = is_selected
                    && state.show_envelope_handles
                    && (is_drag_this_env || hovered_env_pt.is_some());

                if is_over_envelope_handle {
                    interacted_with_note_or_ui = true;
                    if state.dragging_envelope_pt.is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    } else {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                }

                let just_pressed = ui.input(|i| i.pointer.primary_pressed());
                if just_pressed && hovered_env_pt.is_some() {
                    if let Some(pt_idx) = hovered_env_pt {
                        on_before_change();
                        state.dragging_envelope_pt = Some((idx, pt_idx));
                        state.selected_note_index = Some(idx);
                        if !state.selected_note_indices.contains(&idx) {
                            state.selected_note_indices.clear();
                            state.selected_note_indices.insert(idx);
                        }
                    }
                }

                if let Some((drag_idx, pt_idx)) = state.dragging_envelope_pt {
                    if drag_idx == idx && ui.input(|i| i.pointer.primary_down()) {
                        interacted_with_note_or_ui = true;
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        let duration = note.duration_ms.max(1.0);
                        let time = f64::from(mpos.x - x_start) / f64::from(state.px_per_ms);
                        let volume = ((y_bottom - mpos.y) / (y_bottom - y_top)).clamp(0.0, 2.0)
                            as f64
                            * 100.0;
                        pending_envelope_set = Some((idx, pt_idx, time, volume, duration));
                        state.continuous_edit_dirty = true;
                    }
                }

                if hovered_env_pt.is_some()
                    && ui.input(|i| {
                        i.pointer
                            .button_double_clicked(egui::PointerButton::Primary)
                    })
                {
                    if let Some(pt_i) = hovered_env_pt {
                        on_before_change();
                        pending_envelope_reset = Some((idx, pt_i));
                        state.continuous_edit_dirty = true;
                        on_note_changed();
                    }
                }

                if hovered_env_pt.is_some() && ui.input(|i| i.pointer.secondary_clicked()) {
                    if let Some(pt_i) = hovered_env_pt {
                        on_before_change();
                        pending_envelope_reset = Some((idx, pt_i));
                        state.continuous_edit_dirty = true;
                        on_note_changed();
                    }
                }

                if note_rect.contains(mpos)
                    && !pitch_anchor_hit
                    && !is_over_envelope_handle
                    && mpos.y > grid_start_y
                    && mpos.y < grid_end_y
                {
                    interacted_with_note_or_ui = true;

                    if state.active_tool == EditTool::Pointer
                        || state.active_tool == EditTool::Pencil
                    {
                        let is_double_clicked = ui.input(|i| {
                            i.pointer
                                .button_double_clicked(egui::PointerButton::Primary)
                        });
                        let is_enter_on_note = !was_editing_lyric
                            && ui.input(|i| {
                                i.key_pressed(egui::Key::Enter)
                                    && !i.modifiers.command
                                    && !i.modifiers.alt
                            })
                            && !ui.ctx().wants_keyboard_input();
                        if is_double_clicked || is_enter_on_note {
                            state.editing_lyric_index = Some(idx);
                            state.lyric_buffer = note.lyric.clone();
                            state.autocomplete_selected_idx = 0;
                            state.lyric_needs_select_all = true;
                            state.selected_note_index = Some(idx);
                            state.selected_note_indices.clear();
                            state.selected_note_indices.insert(idx);
                        }

                        let is_over_pitch_anchor = state.active_tool == EditTool::PitchDraw
                            && (state.dragging_pitch_pt.is_some()
                                || pitch_curve.iter().any(|pt| {
                                    let px_x = x_start
                                        + (pt.time_offset_ms * state.px_per_ms as f64) as f32;
                                    let px_y = y_center
                                        - ((pt.pitch_offset_cents + note.expressions.pitch_delta)
                                            / 100.0)
                                            as f32
                                            * state.row_height;
                                    mpos.distance(Pos2::new(px_x, px_y)) <= 16.0
                                }));

                        let is_over_consonant_handle = note_consonant_x.is_some_and(|cx| {
                            !resize_handle_left.contains(mpos)
                                && !resize_handle_right.contains(mpos)
                                && (mpos.x - cx).abs() <= 5.5
                        });

                        // Use primary_pressed() (not primary_clicked()) so drag starts
                        // on mouse-down, enabling click-and-drag for resize/move
                        if just_pressed
                            && !is_editing_lyric
                            && state.dragging_note_idx.is_none()
                            && state.dragging_note_consonant.is_none()
                            && state.dragging_pitch_pt.is_none()
                            && state.dragging_envelope_pt.is_none()
                            && !is_over_envelope_handle
                            && !is_over_pitch_anchor
                        {
                            state.selected_note_index = Some(idx);
                            if !state.selected_note_indices.contains(&idx) {
                                state.selected_note_indices.clear();
                                state.selected_note_indices.insert(idx);
                            }
                            if is_over_consonant_handle {
                                if ui.input(|i| i.modifiers.alt) {
                                    on_before_change();
                                    pending_consonant_reset = Some(idx);
                                    state.phoneme_cache_hash = 0;
                                    state.continuous_edit_dirty = true;
                                    on_note_changed();
                                } else {
                                    state.dragging_note_consonant = Some((
                                        idx,
                                        mpos.x + state.horizontal_scroll_offset,
                                        note.expressions.consonant_timing_offset_ms,
                                        false,
                                    ));
                                }
                            } else {
                                on_before_change();
                                state.dragging_note_idx = Some(idx);
                                // Screen position plus scroll is independent of
                                // panel layout, but still follows edge scrolling.
                                state.drag_start_pos = Some(Pos2::new(
                                    mpos.x + state.horizontal_scroll_offset,
                                    mpos.y + state.vertical_scroll_offset,
                                ));
                                state.note_drag_has_moved = false;
                                state.note_original_start_ms = note.position_ms;
                                state.note_original_duration_ms = note.duration_ms;
                                state.note_original_midi = note_midi;
                                state.dragging_is_resize = resize_handle_right.contains(mpos);
                                state.dragging_is_left_resize = resize_handle_left.contains(mpos);

                                if !state.dragging_is_resize && !state.dragging_is_left_resize {
                                    on_preview_freq(midi_to_freq(note_midi as f64));
                                }

                                state.note_original_states = state
                                    .selected_note_indices
                                    .iter()
                                    .filter_map(|&n_idx| {
                                        note_info
                                            .get(n_idx)
                                            .map(|&(midi, pos, dur, _)| (n_idx, pos, dur, midi))
                                    })
                                    .collect();
                            }
                        }

                        if ui.input(|i| i.pointer.secondary_clicked()) {
                            if !state.selected_note_indices.contains(&idx) {
                                state.selected_note_indices.clear();
                                state.selected_note_indices.insert(idx);
                                state.selected_note_index = Some(idx);
                            }
                            state.context_menu_note_idx = Some(idx);
                            state.context_menu_pos = Some(mpos);
                            state.context_menu_hovered_category = None;
                        }
                    } else if state.active_tool == EditTool::Slice {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                        if ui.input(|i| i.pointer.primary_clicked()) {
                            let click_t =
                                ((mpos.x - (rect.min.x + keyboard_width)) / state.px_per_ms) as f64;
                            let snapped_t =
                                apply_snap_with_zoom(click_t, snap_option, bpm, state.px_per_ms);
                            let slice_t = if (snapped_t - note.position_ms) >= 15.0
                                && (note.position_ms + note.duration_ms - snapped_t) >= 15.0
                            {
                                snapped_t
                            } else {
                                click_t
                            };
                            note_to_slice = Some((idx, slice_t));
                        }
                    } else if state.active_tool == EditTool::Eraser {
                        if ui.input(|i| i.pointer.primary_clicked()) {
                            note_to_delete = Some(idx);
                        }
                    }
                }
            }
        }

        if let Some((idx, pt_idx, time, volume, duration)) = pending_envelope_set {
            if let Some(note) = notes.get_mut(idx) {
                note.envelope.set_point(pt_idx, time, volume, duration);
            }
        }
        if let Some((idx, pt_i)) = pending_envelope_reset {
            if let Some(note) = notes.get_mut(idx) {
                note.envelope.reset_point(pt_i);
            }
        }
        if let Some(idx) = pending_consonant_reset {
            if let Some(note) = notes.get_mut(idx) {
                note.expressions.consonant_timing_offset_ms = 0.0;
            }
        }

        pitch_engine::draw_and_interact(
            ui,
            &painter,
            notes,
            &note_info,
            &pending_pitch_handles,
            state,
            theme,
            rect,
            visible_clip,
            keyboard_width,
            grid_start_y,
            mouse_interact_pos,
            on_before_change,
            on_note_changed,
        );

        if let Some(preview) = &state.batch_tools.preview {
            batch_tools::draw_preview(
                &painter, preview, timeline_left, grid_start_y,
                state.px_per_ms, state.row_height, state.min_midi, state.max_midi, theme,
            );
        }

        for (_pill_rect, _pill_bg, lyric, _text_color, is_selected, note_rect) in pending_lyric_tags
        {
            if note_rect.width() < 10.0 {
                continue;
            }

            let clipped = painter.with_clip_rect(note_rect.shrink2(Vec2::new(2.0, 1.0)));

            // Tipografia 2D plana direta sobre o corpo da nota (estilo Synthesizer V),
            // sem cápsula/botão 3D interno ao redor da sílaba.
            let font_size = if note_rect.height() < 16.0 {
                10.5
            } else if note_rect.height() < 22.0 {
                11.5
            } else {
                12.5
            };
            let font = egui::FontId::proportional(font_size);
            let text_pos = Pos2::new(note_rect.min.x + 6.0, note_rect.center().y);
            let final_text_color = theme.note_lyric_color(is_selected);

            clipped.text(
                text_pos,
                egui::Align2::LEFT_CENTER,
                &lyric,
                font,
                final_text_color,
            );
        }

        for (badge_rect, phoneme, integrated, note_rect, _is_selected) in pending_phoneme_badges {
            if integrated {
                // Rótulo 2D flat limpo acima da nota com plate protetor
                let chip_bg = theme.c32_alpha(theme.bg_panel, 0.92);
                painter.rect_filled(badge_rect, Rounding::same(2.0), chip_bg);
                painter.rect_stroke(
                    badge_rect,
                    Rounding::same(2.0),
                    Stroke::new(0.5_f32, theme.grid_line_sub_c32()),
                );
                painter.with_clip_rect(badge_rect).text(
                    badge_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    phoneme,
                    egui::FontId::proportional(9.0),
                    theme.text_primary_c32(),
                );
            } else {
                painter.circle_filled(
                    badge_rect.center(),
                    2.5,
                    theme.note_stroke_c32().linear_multiply(0.72),
                );
                ui.interact(
                    badge_rect,
                    ui.make_persistent_id((
                        "phoneme_marker",
                        note_rect.min.x.to_bits(),
                        note_rect.min.y.to_bits(),
                    )),
                    egui::Sense::hover(),
                )
                .on_hover_text(format!("Fonema: {phoneme}"));
            }
        }

        for (badge_rect, mode) in pending_mode_badges {
            painter.rect_filled(
                badge_rect,
                Rounding::same(6.0),
                theme.c32_alpha(theme.accent_color, 170.0 / 255.0),
            );
            painter.text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                "ƒ",
                egui::FontId::proportional(10.0),
                theme.text_primary_c32(),
            );
            ui.interact(
                badge_rect,
                ui.make_persistent_id(("phonemizer_mode_badge", &mode)),
                egui::Sense::hover(),
            )
            .on_hover_text(format!("Fonemizador: {mode}"));
        }

        for (index, button_rect) in vibrato_buttons {
            if let Some(note) = notes.get(index) {
                let original_vibrato = note.vibrato.clone();
                let mut vibrato = original_vibrato.clone();
                vibrato_button::draw_vibrato(
                    ui,
                    &mut vibrato,
                    index,
                    button_rect,
                    theme,
                    lang,
                    on_before_change,
                    on_note_changed,
                );
                if vibrato != original_vibrato {
                    if let Some(note_mut) = notes.get_mut(index) {
                        note_mut.vibrato = vibrato;
                    }
                }
            }
        }

        let mut lyric_text_id = None;
        if let Some((idx, edit_rect, x_start, y_bottom)) = pending_lyric_edit {
            painter.rect_filled(
                edit_rect.expand(2.0),
                Rounding::same(5.0),
                theme.bg_panel_c32(),
            );
            painter.rect_stroke(
                edit_rect.expand(2.0),
                Rounding::same(5.0),
                Stroke::new(2.0_f32, theme.note_stroke_c32()),
            );

            let mut text_lost_focus = false;
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(edit_rect), |ui| {
                let text_id = ui.make_persistent_id(format!("note_lyric_text_edit_{}", idx));
                lyric_text_id = Some(text_id);

                if state.lyric_needs_select_all {
                    let char_count = state.lyric_buffer.chars().count();
                    let mut te_state = egui::text_edit::TextEditState::default();
                    te_state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(char_count),
                        )));
                    te_state.store(ui.ctx(), text_id);
                    state.lyric_needs_select_all = false;
                }

                let text_resp = ui.add(
                    egui::TextEdit::singleline(&mut state.lyric_buffer)
                        .id(text_id)
                        .text_color(theme.text_primary_c32())
                        .desired_width(edit_rect.width())
                        .font(egui::FontId::proportional(13.0)),
                );

                if ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab) || i.key_pressed(Key::Escape)) {
                    text_resp.surrender_focus();
                } else {
                    text_resp.request_focus();
                }
                text_lost_focus = text_resp.lost_focus();
            });

            if let Some(vb) = voicebank {
                let query = active_phoneme_query(&state.lyric_buffer);
                let has_separator = state
                    .lyric_buffer
                    .chars()
                    .any(|character| PHONEME_SEPARATORS.contains(&character));
                let cache_key = format!(
                    "{}\0{}\0{}\0{}",
                    vb.root_path.display(),
                    vb.entries.len(),
                    has_separator,
                    query
                );
                let query_changed = cache_key != state.autocomplete_cache_key;
                if query_changed {
                    state.autocomplete_cache_key = cache_key;
                    state.autocomplete_candidates.clear();
                }
                if query_changed && (!query.is_empty() || has_separator) {
                    let mut seen = HashSet::new();
                    let matches = vb.search_entries(query, "All Folders");
                    for (alias, _) in matches {
                        if seen.insert(alias.clone()) {
                            state.autocomplete_candidates.push(alias.clone());
                        }
                    }
                    state.autocomplete_candidates.sort();
                    // A janela exibe poucas linhas; limitar o cache evita cópias
                    // enormes ao listar um voicebank inteiro após um separador.
                    state.autocomplete_candidates.truncate(200);
                }
            } else {
                state.autocomplete_cache_key.clear();
                state.autocomplete_candidates.clear();
            }
            let candidates = state.autocomplete_candidates.clone();
            if !candidates.is_empty() {
                state.autocomplete_selected_idx %= candidates.len();
            }

            let popup_rect = if !candidates.is_empty() {
                let popup_pos = Pos2::new(x_start, y_bottom + 4.0);
                let popup_height = (candidates.len() as f32 * 20.0 + 24.0).min(170.0);
                Some(Rect::from_min_size(
                    popup_pos,
                    Vec2::new(180.0, popup_height),
                ))
            } else {
                None
            };

            if let Some(p_rect) = popup_rect {
                egui::Area::new(egui::Id::new(format!("oto_autocomplete_popup_{}", idx)))
                    .fixed_pos(p_rect.min)
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::popup(ui.style())
                            .fill(theme.bg_panel_c32())
                            .show(ui, |ui| {
                                ui.set_max_width(180.0);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "oto.ini Suggestions ({})",
                                        candidates.len()
                                    ))
                                    .size(10.0)
                                    .color(theme.text_primary_c32()),
                                );
                                ui.separator();

                                egui::ScrollArea::vertical()
                                    .max_height(140.0)
                                    .show(ui, |ui| {
                                        for (cand_i, cand) in candidates.iter().enumerate() {
                                            let is_cand_sel =
                                                state.autocomplete_selected_idx == cand_i;
                                            let text_widget = if is_cand_sel {
                                                egui::RichText::new(cand)
                                                    .strong()
                                                    .color(theme.note_selected_fill_c32())
                                            } else {
                                                egui::RichText::new(cand)
                                                    .color(theme.text_primary_c32())
                                            };

                                            if ui
                                                .selectable_label(is_cand_sel, text_widget)
                                                .clicked()
                                            {
                                                commit_lyric_edit = Some((
                                                    idx,
                                                    replace_active_phoneme(
                                                        &state.lyric_buffer,
                                                        cand,
                                                    ),
                                                    None,
                                                ));
                                            }
                                        }
                                    });
                            });
                    });
            }

            if ui.input(|i| i.key_pressed(Key::ArrowDown)) && !candidates.is_empty() {
                state.autocomplete_selected_idx =
                    (state.autocomplete_selected_idx + 1) % candidates.len();
            }
            if ui.input(|i| i.key_pressed(Key::ArrowUp)) && !candidates.is_empty() {
                state.autocomplete_selected_idx = if state.autocomplete_selected_idx == 0 {
                    candidates.len() - 1
                } else {
                    state.autocomplete_selected_idx - 1
                };
            }

            let is_clicked_outside = ui.input(|i| i.pointer.primary_clicked())
                && mouse_interact_pos.is_some_and(|mpos| {
                    !edit_rect.contains(mpos) && popup_rect.is_none_or(|pr| !pr.contains(mpos))
                });

            let is_escape = ui.input(|i| i.key_pressed(Key::Escape));
            let is_enter = ui.input(|i| i.key_pressed(Key::Enter));
            let is_tab = ui.input(|i| i.key_pressed(Key::Tab));
            let is_shift = ui.input(|i| i.modifiers.shift);

            if is_escape {
                state.editing_lyric_index = None;
            } else if commit_lyric_edit.is_none()
                && (text_lost_focus || is_clicked_outside || is_enter || is_tab)
            {
                let final_lyric = if !state.lyric_buffer.trim().is_empty() {
                    state.lyric_buffer.trim().to_string()
                } else {
                    notes[idx].lyric.clone()
                };
                let next_edit_idx = if is_tab {
                    if is_shift {
                        if idx > 0 {
                            Some(idx - 1)
                        } else {
                            None
                        }
                    } else if idx + 1 < notes.len() {
                        Some(idx + 1)
                    } else {
                        None
                    }
                } else {
                    None
                };
                commit_lyric_edit = Some((idx, final_lyric, next_edit_idx));
            }
        }

        if commit_lyric_edit.is_some() || (was_editing_lyric && state.editing_lyric_index.is_none()) {
            if let Some(id) = lyric_text_id { ui.memory_mut(|memory| memory.surrender_focus(id)); }
        }

        if let Some((idx, new_lyric, next_edit_idx)) = commit_lyric_edit {
            if idx < notes.len() && notes[idx].lyric != new_lyric {
                on_before_change();
                notes[idx].lyric = new_lyric;
                on_note_changed();
            }
            if let Some(next_idx) = next_edit_idx {
                if next_idx < notes.len() {
                    state.editing_lyric_index = Some(next_idx);
                    state.lyric_buffer = notes[next_idx].lyric.clone();
                    state.autocomplete_selected_idx = 0;
                    state.lyric_needs_select_all = true;
                    state.selected_note_index = Some(next_idx);
                    state.selected_note_indices.clear();
                    state.selected_note_indices.insert(next_idx);
                } else {
                    state.editing_lyric_index = None;
                }
            } else {
                state.editing_lyric_index = None;
            }
        }

        if ui.input(|i| i.pointer.primary_released() || i.pointer.secondary_released()) {
            state.shift_locked_drawer_norm = None;
            if state.dragging_envelope_pt.is_some() {
                state.dragging_envelope_pt = None;
            }
            if state.dragging_pitch_pt.is_some() {
                state.dragging_pitch_pt = None;
            }
            if state.continuous_edit_dirty {
                state.continuous_edit_dirty = false;
                on_note_changed();
            }
        }

        if let Some(del_idx) = note_to_delete {
            on_before_change();
            notes.remove(del_idx);
            state.selected_note_indices.remove(&del_idx);
            if state.selected_note_index == Some(del_idx) {
                state.selected_note_index = None;
            }
            on_note_changed();
        }

        if let Some((slice_idx, slice_time_ms)) = note_to_slice {
            if slice_idx < notes.len() {
                let orig_pos = notes[slice_idx].position_ms;
                let orig_dur = notes[slice_idx].duration_ms;
                let split_offset = slice_time_ms - orig_pos;
                if split_offset >= 15.0 && split_offset <= orig_dur - 15.0 {
                    on_before_change();
                    let mut second_note = notes[slice_idx].clone();
                    notes[slice_idx].duration_ms = split_offset;
                    notes[slice_idx].phoneme_durations_ms.clear();
                    second_note.position_ms = slice_time_ms;
                    second_note.duration_ms = orig_dur - split_offset;
                    second_note.lyric = "+".to_string();
                    second_note.phoneme_durations_ms.clear();
                    notes.insert(slice_idx + 1, second_note);
                    state.selected_note_index = Some(slice_idx + 1);
                    state.selected_note_indices.clear();
                    state.selected_note_indices.insert(slice_idx + 1);
                    on_note_changed();
                }
            }
        }

        if !was_editing_lyric && state.editing_lyric_index.is_none() {
            let keyboard_owned_by_widget = ui.ctx().wants_keyboard_input();
            let (select_all, delete_sel, arrow_up, arrow_down, is_shift, press_enter) =
                ui.input(|i| {
                    (
                        !keyboard_owned_by_widget
                            && i.modifiers.command
                            && i.key_pressed(egui::Key::A),
                        !keyboard_owned_by_widget
                            && (i.key_pressed(egui::Key::Delete)
                                || i.key_pressed(egui::Key::Backspace)),
                        !keyboard_owned_by_widget && i.key_pressed(egui::Key::ArrowUp),
                        !keyboard_owned_by_widget && i.key_pressed(egui::Key::ArrowDown),
                        i.modifiers.shift,
                        !keyboard_owned_by_widget
                            && i.key_pressed(egui::Key::Enter)
                            && !i.modifiers.command
                            && !i.modifiers.alt,
                    )
                });

            if press_enter {
                let target_idx = state
                    .selected_note_index
                    .or_else(|| state.selected_note_indices.iter().next().copied());
                if let Some(sel_idx) = target_idx {
                    if sel_idx < notes.len() {
                        state.editing_lyric_index = Some(sel_idx);
                        state.lyric_buffer = notes[sel_idx].lyric.clone();
                        state.autocomplete_selected_idx = 0;
                        state.lyric_needs_select_all = true;
                    }
                }
            }

            if select_all {
                state.selected_note_indices = (0..notes.len()).collect();
                if !notes.is_empty() {
                    state.selected_note_index = Some(0);
                }
            }

            if delete_sel && !state.selected_note_indices.is_empty() {
                on_before_change();
                let mut to_delete: Vec<usize> =
                    state.selected_note_indices.iter().copied().collect();
                to_delete.sort_by(|a, b| b.cmp(a));
                for d_idx in to_delete {
                    if d_idx < notes.len() {
                        notes.remove(d_idx);
                    }
                }
                state.selected_note_indices.clear();
                state.selected_note_index = None;
                on_note_changed();
            }

            if (arrow_up || arrow_down) && !state.selected_note_indices.is_empty() {
                on_before_change();
                let shift_amt = if is_shift { 12 } else { 1 };
                let delta = if arrow_up { shift_amt } else { -shift_amt };
                for &n_idx in &state.selected_note_indices {
                    if n_idx < notes.len() {
                        let curr_midi = notes[n_idx].midi_key();
                        let new_midi = (curr_midi as i16 + delta)
                            .clamp(state.min_midi as i16, state.max_midi as i16)
                            as u8;
                        notes[n_idx].pitch = midi_to_note_name(new_midi);
                    }
                }
                on_note_changed();
            }
        }

        if state.active_tool == EditTool::Pointer || state.active_tool == EditTool::Pencil {
            if let Some((drag_idx, init_x, init_offset, snapshot_saved)) =
                state.dragging_note_consonant
            {
                if ui.input(|i| i.pointer.primary_down()) {
                    if let Some(current_screen_pos) = ui
                        .input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()))
                        .filter(|pos| piano_roll_owns_pointer(ui.ctx(), piano_roll_layer_id, *pos))
                    {
                        let delta_px =
                            (current_screen_pos.x + state.horizontal_scroll_offset) - init_x;
                        if drag_idx < notes.len() && delta_px.abs() > 1.5 {
                            if !snapshot_saved {
                                on_before_change();
                                state.dragging_note_consonant =
                                    Some((drag_idx, init_x, init_offset, true));
                            }
                            let delta_ms = delta_px as f64 / state.px_per_ms as f64;
                            let oto_c =
                                state.oto_consonant_cache.get(drag_idx).copied().unwrap_or(0.0);
                            crate::gui::phoneme_ruler::apply_consonant_timing_drag(
                                &mut notes[drag_idx],
                                oto_c,
                                init_offset,
                                delta_ms,
                            );
                            state.continuous_edit_dirty = true;
                        }
                    }
                } else {
                    state.dragging_note_consonant = None;
                    if snapshot_saved {
                        state.phoneme_cache_hash = 0;
                        state.continuous_edit_dirty = false;
                        on_note_changed();
                    }
                }
            }
            if let (Some(drag_idx), Some(start_pos_canvas)) =
                (state.dragging_note_idx, state.drag_start_pos)
            {
                if ui.input(|i| i.pointer.primary_down()) {
                    if let Some(current_screen_pos) = ui
                        .input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()))
                        .filter(|pos| piano_roll_owns_pointer(ui.ctx(), piano_roll_layer_id, *pos))
                    {
                        let current_canvas_x =
                            current_screen_pos.x + state.horizontal_scroll_offset;
                        let current_canvas_y =
                            current_screen_pos.y + state.vertical_scroll_offset;
                        let delta_x = current_canvas_x - start_pos_canvas.x;
                        let delta_y = current_canvas_y - start_pos_canvas.y;
                        let delta_ms = delta_x as f64 / state.px_per_ms as f64;

                        // A viewport or panel movement must never turn a click
                        // into an edit. Latch real pointer movement so dragging
                        // back to the press position also restores the note.
                        state.note_drag_has_moved |= ui.input(|input| {
                            input.pointer.press_origin().is_some_and(|origin| {
                                let delta = current_screen_pos - origin;
                                delta.x.abs() > 2.0 || delta.y.abs() > 2.0
                            })
                        });
                        if drag_idx < notes.len() && state.note_drag_has_moved {
                            if state.dragging_is_resize {
                                let raw_dur =
                                    (state.note_original_duration_ms + delta_ms).max(20.0);
                                let new_main_dur = apply_snap_with_zoom(
                                    raw_dur,
                                    snap_option,
                                    bpm,
                                    state.px_per_ms,
                                )
                                .max(20.0);
                                let dur_diff = new_main_dur - state.note_original_duration_ms;

                                if state.note_original_states.len() > 1 {
                                    for &(n_idx, _, orig_dur, _) in &state.note_original_states {
                                        if n_idx < notes.len() {
                                            notes[n_idx].duration_ms =
                                                (orig_dur + dur_diff).max(20.0);
                                        }
                                    }
                                } else {
                                    notes[drag_idx].duration_ms = new_main_dur;
                                }
                            } else if state.dragging_is_left_resize {
                                let original_end_ms =
                                    state.note_original_start_ms + state.note_original_duration_ms;
                                let raw_new_start =
                                    (state.note_original_start_ms + delta_ms).max(0.0);
                                let new_start = apply_snap_with_zoom(
                                    raw_new_start,
                                    snap_option,
                                    bpm,
                                    state.px_per_ms,
                                )
                                .max(0.0);
                                let new_dur = (original_end_ms - new_start).max(20.0);
                                let start_diff = new_start - state.note_original_start_ms;

                                if state.note_original_states.len() > 1 {
                                    for &(n_idx, orig_pos, orig_dur, _) in
                                        &state.note_original_states
                                    {
                                        if n_idx < notes.len() {
                                            let n_orig_end = orig_pos + orig_dur;
                                            let n_new_start = (orig_pos + start_diff).max(0.0);
                                            notes[n_idx].position_ms = n_new_start;
                                            notes[n_idx].duration_ms =
                                                (n_orig_end - n_new_start).max(20.0);
                                        }
                                    }
                                } else {
                                    notes[drag_idx].position_ms = new_start;
                                    notes[drag_idx].duration_ms = new_dur;
                                }
                            } else {
                                // Full note move (position + pitch relative to original drag start snapshot)
                                let delta_semitones = -(delta_y / state.row_height).round() as i32;
                                let raw_pos = (state.note_original_start_ms + delta_ms).max(0.0);
                                let new_pos = apply_snap_with_zoom(
                                    raw_pos,
                                    snap_option,
                                    bpm,
                                    state.px_per_ms,
                                )
                                .max(0.0);
                                let pos_diff = new_pos - state.note_original_start_ms;

                                if state.note_original_states.len() > 1 {
                                    // Apply one shared, grid-snapped delta to the
                                    // whole selection.  Clamp the delta once at
                                    // the left edge so notes never lose their
                                    // relative spacing when the group reaches 0.
                                    let min_orig_pos = state
                                        .note_original_states
                                        .iter()
                                        .map(|&(_, orig_pos, _, _)| orig_pos)
                                        .fold(f64::INFINITY, f64::min);
                                    let group_pos_diff = pos_diff.max(-min_orig_pos);
                                    for &(n_idx, orig_pos, _, orig_midi) in
                                        &state.note_original_states
                                    {
                                        if n_idx < notes.len() {
                                            let n_new_pos = orig_pos + group_pos_diff;
                                            let n_new_midi = (orig_midi as i32 + delta_semitones)
                                                .clamp(state.min_midi as i32, state.max_midi as i32)
                                                as u8;
                                            notes[n_idx].position_ms = n_new_pos;
                                            notes[n_idx].set_midi_key(n_new_midi);
                                        }
                                    }
                                } else {
                                    let new_m = (state.note_original_midi as i32 + delta_semitones)
                                        .clamp(state.min_midi as i32, state.max_midi as i32)
                                        as u8;
                                    if new_m != notes[drag_idx].midi_key() {
                                        on_preview_freq(midi_to_freq(new_m as f64));
                                    }
                                    notes[drag_idx].position_ms = new_pos;
                                    notes[drag_idx].set_midi_key(new_m);
                                }
                            }
                        }
                    }
                } else {
                    let note_was_changed = if state.note_original_states.len() > 1 {
                        state.note_original_states.iter().any(
                            |&(n_idx, orig_pos, orig_dur, orig_midi)| {
                                notes.get(n_idx).is_some_and(|note| {
                                    (note.position_ms - orig_pos).abs() > f64::EPSILON
                                        || (note.duration_ms - orig_dur).abs() > f64::EPSILON
                                        || note.midi_key() != orig_midi
                                })
                            },
                        )
                    } else {
                        notes.get(drag_idx).is_some_and(|note| {
                            (note.position_ms - state.note_original_start_ms).abs() > f64::EPSILON
                                || (note.duration_ms - state.note_original_duration_ms).abs()
                                    > f64::EPSILON
                                || note.midi_key() != state.note_original_midi
                        })
                    };
                    state.dragging_note_idx = None;
                    state.note_drag_has_moved = false;
                    state.drag_start_pos = None;
                    state.dragging_is_left_resize = false;
                    state.dragging_is_resize = false;
                    state.note_original_states.clear();
                    if note_was_changed {
                        if state.auto_cut {
                            crate::gui::note_actions::resolve_monophonic_overlaps(notes);
                        }
                        on_note_changed();
                    }
                }
            }
        } else {
            state.dragging_note_idx = None;
            state.note_drag_has_moved = false;
            state.dragging_note_consonant = None;
            state.drag_start_pos = None;
            state.dragging_is_left_resize = false;
            state.dragging_is_resize = false;
            state.note_original_states.clear();
        }

        if let Some(c_idx) = state.creating_note_idx {
            if let (Some(note), Some(mpos)) = (notes.get_mut(c_idx), mouse_interact_pos) {
                let curr_x = mpos.x - (rect.min.x + keyboard_width);
                let curr_ms = (curr_x / state.px_per_ms) as f64;
                note.duration_ms = apply_snap_with_zoom(
                    (curr_ms - note.position_ms).max(50.0),
                    snap_option,
                    bpm,
                    state.px_per_ms,
                )
                .max(50.0);
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                state.creating_note_idx = None;
                state.drag_start_pos = None;
                if let Some(note) = notes.get(c_idx) {
                    on_preview_freq(midi_to_freq(note.midi_key() as f64));
                    on_note_changed();
                }
            }
        }

        let is_primary_down = ui.input(|i| i.pointer.primary_down());
        let latest_pointer_pos = ui
            .input(|i| i.pointer.latest_pos())
            .or(mouse_interact_pos)
            .filter(|pos| piano_roll_owns_pointer(ui.ctx(), piano_roll_layer_id, *pos));

        // Edge autoscroll for piano roll marquee selection and note dragging
        let is_marquee_dragging = state.marquee_start.is_some() && is_primary_down;
        let is_note_dragging = (state.dragging_note_idx.is_some()) && is_primary_down;

        if (is_marquee_dragging || is_note_dragging) && !state.is_middle_panning {
            if let Some(pos) = latest_pointer_pos {
                let edge_margin = 40.0f32;
                let left_edge = visible_clip.min.x + keyboard_width + edge_margin;
                let right_edge = visible_clip.max.x - edge_margin;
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

        if is_marquee_dragging {
            if let Some(pos) = latest_pointer_pos {
                let clamped_pos = Pos2::new(
                    pos.x.max(rect.min.x + keyboard_width),
                    pos.y.clamp(grid_start_y, grid_end_y),
                );
                state.marquee_current = Some(clamped_pos);
            }

            if let (Some(m_start_canvas), Some(m_curr_screen)) =
                (state.marquee_start, state.marquee_current)
            {
                let m_start_screen =
                    Pos2::new(rect.min.x + m_start_canvas.x, rect.min.y + m_start_canvas.y);
                let sel_rect = Rect::from_two_pos(m_start_screen, m_curr_screen);
                painter.rect_filled(
                    sel_rect,
                    Rounding::same(2.0),
                    theme.c32_alpha(theme.accent_color, 35.0 / 255.0),
                );
                painter.rect_stroke(
                    sel_rect,
                    Rounding::same(2.0),
                    Stroke::new(1.2_f32, theme.note_selected_fill_c32()),
                );

                state.selected_note_indices.clear();
                for (n_i, note) in notes.iter().enumerate() {
                    let n_midi = note.midi_key();
                    if n_midi >= state.min_midi && n_midi <= state.max_midi {
                        let key_i = (state.max_midi - n_midi) as f32;
                        let y_t = grid_start_y + key_i * state.row_height + 2.0;
                        let y_b = y_t + state.row_height - 4.0;
                        let x_s = rect.min.x
                            + keyboard_width
                            + (note.position_ms * state.px_per_ms as f64) as f32;
                        let x_e = x_s + (note.duration_ms * state.px_per_ms as f64) as f32;
                        let n_rect = Rect::from_min_max(Pos2::new(x_s, y_t), Pos2::new(x_e, y_b));

                        if sel_rect.intersects(n_rect) {
                            state.selected_note_indices.insert(n_i);
                        }
                    }
                }
            }
        }

        if !is_primary_down {
            state.marquee_start = None;
            state.marquee_current = None;
        }

        if let Some(mpos) = mouse_interact_pos {
            let is_hovering_canvas = response.hovered() && ui.clip_rect().contains(mpos);
            if is_hovering_canvas
                && mpos.x > rect.min.x + keyboard_width
                && mpos.y > grid_start_y
                && mpos.y < grid_end_y
                && state.editing_lyric_index.is_none()
            {
                match state.active_tool {
                    EditTool::Audition => {
                        if ui.input(|i| i.pointer.primary_pressed()) {
                            let key_idx = ((mpos.y - grid_start_y) / state.row_height).floor() as u8;
                            let midi = state.max_midi.saturating_sub(key_idx)
                                .clamp(state.min_midi, state.max_midi);
                            on_preview_freq(midi_to_freq(midi as f64));
                        }
                    }

                    EditTool::Chord => {
                        if ui.input(|i| i.pointer.primary_pressed()) && state.dragging_note_idx.is_none() {
                            let click_x = mpos.x - (rect.min.x + keyboard_width);
                            let start_ms = apply_snap_with_zoom(
                                (click_x / state.px_per_ms) as f64,
                                snap_option,
                                bpm,
                                state.px_per_ms,
                            ).max(0.0);
                            let key_idx = ((mpos.y - grid_start_y) / state.row_height).floor() as u8;
                            let root_midi = state.max_midi.saturating_sub(key_idx)
                                .clamp(state.min_midi, state.max_midi);
                            let intervals = state.chord_quality.intervals();
                            let pitches: Vec<u8> = intervals.iter()
                                .filter_map(|interval| root_midi.checked_add(*interval))
                                .filter(|midi| *midi <= state.max_midi)
                                .collect();
                            let pitches_to_insert: Vec<u8> = pitches.into_iter().filter(|midi| {
                                !notes.iter().any(|note| {
                                    note.midi_key() == *midi
                                        && (note.position_ms - start_ms).abs() < 1.0
                                })
                            }).collect();
                            if !pitches_to_insert.is_empty() {
                                on_before_change();
                                state.selected_note_indices.clear();
                                let mut root_note_index = None;
                                for midi in pitches_to_insert {
                                    let mut note = UNote::new(
                                        &state.default_note_lyric,
                                        midi_to_note_name(midi),
                                        start_ms,
                                        state.default_note_duration_ms.max(1.0),
                                    );
                                    note.expressions.dynamics = state.default_note_dynamics;
                                    note.expressions.volume = state.default_note_volume;
                                    note.expressions.attack = state.default_note_attack;
                                    note.expressions.decay = state.default_note_decay;
                                    notes.push(note);
                                    let new_index = notes.len() - 1;
                                    state.selected_note_indices.insert(new_index);
                                    if midi == root_midi {
                                        root_note_index = Some(new_index);
                                    }
                                }
                                state.selected_note_index = root_note_index
                                    .or_else(|| state.selected_note_indices.iter().next().copied());
                                on_preview_freq(midi_to_freq(root_midi as f64));
                                on_note_changed();
                            }
                        }
                    }

                    EditTool::Pointer => {
                        if response.drag_started()
                            && !interacted_with_note_or_ui
                            && state.dragging_note_idx.is_none()
                            && state.dragging_note_consonant.is_none()
                        {
                            let canvas_start = Pos2::new(mpos.x - rect.min.x, mpos.y - rect.min.y);
                            state.marquee_start = Some(canvas_start);
                            state.marquee_current = Some(mpos);
                        }

                        if response.clicked()
                            && !interacted_with_note_or_ui
                            && state.dragging_note_idx.is_none()
                            && state.dragging_note_consonant.is_none()
                        {
                            let click_x = mpos.x - (rect.min.x + keyboard_width);
                            let raw_t = (click_x / state.px_per_ms) as f64;
                            let scrubbed_t = apply_snap_with_zoom(
                                raw_t.max(0.0),
                                snap_option,
                                bpm,
                                state.px_per_ms,
                            );
                            state.playhead_ms = scrubbed_t;
                            on_playhead_scrubbed(scrubbed_t);
                            state.selected_note_indices.clear();
                            state.selected_note_index = None;
                        }
                    }

                    EditTool::Pencil => {
                        if ui.input(|i| i.pointer.primary_pressed())
                            && state.creating_note_idx.is_none()
                            && state.dragging_note_idx.is_none()
                            && !interacted_with_note_or_ui
                        {
                            on_before_change();
                            let click_x = mpos.x - (rect.min.x + keyboard_width);
                            let raw_start_ms = (click_x / state.px_per_ms) as f64;
                            let click_start_ms = apply_snap_with_zoom(
                                raw_start_ms,
                                snap_option,
                                bpm,
                                state.px_per_ms,
                            )
                            .max(0.0);
                            let key_idx =
                                ((mpos.y - grid_start_y) / state.row_height).floor() as u8;
                            let click_midi = (state.max_midi.saturating_sub(key_idx))
                                .clamp(state.min_midi, state.max_midi);

                            let new_note = UNote::new(
                                &state.default_note_lyric,
                                midi_to_note_name(click_midi),
                                click_start_ms,
                                state.default_note_duration_ms.max(1.0),
                            );
                            let mut new_note = new_note;
                            new_note.expressions.dynamics = state.default_note_dynamics;
                            new_note.expressions.volume = state.default_note_volume;
                            new_note.expressions.attack = state.default_note_attack;
                            new_note.expressions.decay = state.default_note_decay;
                            notes.push(new_note);
                            let new_idx = notes.len() - 1;
                            state.creating_note_idx = Some(new_idx);
                            state.selected_note_index = Some(new_idx);
                            state.drag_start_pos = Some(mpos);

                            let freq = midi_to_freq(click_midi as f64);
                            on_preview_freq(freq);
                        }
                    }

                    EditTool::Brush => {
                        if ui.input(|i| i.pointer.primary_down()) && !interacted_with_note_or_ui {
                            let click_x = mpos.x - (rect.min.x + keyboard_width);
                            let raw_start_ms = (click_x / state.px_per_ms) as f64;
                            let snap_step_ms = snap_option
                                .step_ms_with_zoom(bpm, state.px_per_ms)
                                .unwrap_or(250.0);
                            let snapped_ms = apply_snap_with_zoom(
                                raw_start_ms,
                                snap_option,
                                bpm,
                                state.px_per_ms,
                            )
                            .max(0.0);
                            let key_idx =
                                ((mpos.y - grid_start_y) / state.row_height).floor() as u8;
                            let click_midi = (state.max_midi.saturating_sub(key_idx))
                                .clamp(state.min_midi, state.max_midi);

                            if state.brush_last_painted_key_and_time
                                != Some((click_midi, snapped_ms))
                            {
                                state.brush_last_painted_key_and_time =
                                    Some((click_midi, snapped_ms));
                                let exists = notes.iter().any(|n| {
                                    n.midi_key() == click_midi
                                        && (n.position_ms - snapped_ms).abs()
                                            < (snap_step_ms * 0.45)
                                });
                                if !exists {
                                    on_before_change();
                                    let mut new_note = UNote::new(
                                        &state.default_note_lyric,
                                        midi_to_note_name(click_midi),
                                        snapped_ms,
                                        snap_step_ms.max(20.0),
                                    );
                                    new_note.expressions.dynamics = state.default_note_dynamics;
                                    new_note.expressions.volume = state.default_note_volume;
                                    notes.push(new_note);
                                    let freq = midi_to_freq(click_midi as f64);
                                    on_preview_freq(freq);
                                    on_note_changed();
                                }
                            }
                        } else if !ui.input(|i| i.pointer.primary_down()) {
                            state.brush_last_painted_key_and_time = None;
                        }
                    }

                    EditTool::Eraser => {
                        if ui.input(|i| i.pointer.primary_down()) && !interacted_with_note_or_ui {
                            let click_x = mpos.x - (rect.min.x + keyboard_width);
                            let mouse_ms = (click_x / state.px_per_ms) as f64;
                            let key_idx =
                                ((mpos.y - grid_start_y) / state.row_height).floor() as u8;
                            let click_midi = (state.max_midi.saturating_sub(key_idx))
                                .clamp(state.min_midi, state.max_midi);

                            let initial_len = notes.len();
                            notes.retain(|n| {
                                let matches_key = n.midi_key() == click_midi;
                                let matches_time = mouse_ms >= n.position_ms
                                    && mouse_ms <= n.position_ms + n.duration_ms;
                                !(matches_key && matches_time)
                            });
                            if notes.len() != initial_len {
                                on_before_change();
                                state.selected_note_indices.clear();
                                state.selected_note_index = None;
                                on_note_changed();
                            }
                        }
                    }

                    EditTool::Annotation => {
                        let click_x = mpos.x - (rect.min.x + keyboard_width);
                        let mouse_ms = (click_x / state.px_per_ms) as f64;
                        let midi_f = (state.max_midi as f64)
                            - ((mpos.y - grid_start_y) / state.row_height) as f64;

                        if ui.input(|i| i.pointer.primary_pressed()) {
                            match state.active_annotation_tool {
                                crate::gui::types::AnnotationSubTool::Pen
                                | crate::gui::types::AnnotationSubTool::Highlighter => {
                                    state.active_drawing_stroke = Some(vec![(mouse_ms, midi_f)]);
                                }
                                crate::gui::types::AnnotationSubTool::Line
                                | crate::gui::types::AnnotationSubTool::Rectangle
                                | crate::gui::types::AnnotationSubTool::Ellipse => {
                                    state.active_annotation_start = Some((mouse_ms, midi_f));
                                    state.active_drawing_stroke = Some(vec![(mouse_ms, midi_f)]);
                                }
                                crate::gui::types::AnnotationSubTool::TextNote
                                | crate::gui::types::AnnotationSubTool::Number
                                | crate::gui::types::AnnotationSubTool::Countdown => {
                                    on_before_change();
                                    let now_ms = ui.input(|i| i.time) * 1000.0;
                                    let (countdown_bars, text) = match state.active_annotation_tool {
                                        crate::gui::types::AnnotationSubTool::Number => (0, state.annotation_next_number.to_string()),
                                        crate::gui::types::AnnotationSubTool::Countdown => (state.annotation_countdown_bars.max(1), String::new()),
                                        _ => (0, if state.annotation_text.trim().is_empty() { "Anotação".to_string() } else { state.annotation_text.clone() }),
                                    };
                                    if countdown_bars > 0 {
                                        let bar_ms = 60000.0 / bpm.max(1.0)
                                            * 4.0 / f64::from(time_signature_denominator.max(1))
                                            * f64::from(time_signature_numerator.max(1));
                                        for index in 0..countdown_bars {
                                            let label = (countdown_bars - index).to_string();
                                            project_annotations.push(crate::project::model::UPianoRollAnnotation {
                                                id: format!("countdown_{}_{}", now_ms as u64, index),
                                                track_index: None,
                                                kind: crate::project::model::AnnotationKind::TextNote {
                                                    time_ms: mouse_ms + f64::from(index) * bar_ms,
                                                    midi_pitch: midi_f,
                                                    text: label,
                                                    color: state.active_annotation_color,
                                                    font_size: (state.annotation_font_size + 4.0).clamp(12.0, 48.0),
                                                    monospace: true,
                                                },
                                                created_at_ms: now_ms,
                                            });
                                        }
                                    } else {
                                        let is_number = state.active_annotation_tool == crate::gui::types::AnnotationSubTool::Number;
                                        project_annotations.push(crate::project::model::UPianoRollAnnotation {
                                            id: format!("annotation_{}", now_ms as u64),
                                            track_index: None,
                                            kind: crate::project::model::AnnotationKind::TextNote {
                                                time_ms: mouse_ms,
                                                midi_pitch: midi_f,
                                                text,
                                                color: state.active_annotation_color,
                                                font_size: if is_number { state.annotation_font_size.max(16.0) } else { state.annotation_font_size },
                                                monospace: is_number || state.annotation_font_monospace,
                                            },
                                            created_at_ms: now_ms,
                                        });
                                        if is_number {
                                            state.annotation_next_number = state.annotation_next_number.saturating_add(1);
                                        }
                                    }
                                    on_note_changed();
                                }
                                crate::gui::types::AnnotationSubTool::Eraser => {
                                    state.annotation_erase_changed = false;
                                }
                            }
                        } else if state.active_annotation_tool == crate::gui::types::AnnotationSubTool::Eraser
                            && ui.input(|i| i.pointer.primary_down())
                        {
                            let hit_indices: std::collections::HashSet<usize> = project_annotations
                                .iter()
                                .enumerate()
                                .filter_map(|(index, annotation)| {
                                    annotations::hit_test(annotation, mouse_ms, midi_f, state.px_per_ms, state.row_height)
                                        .then_some(index)
                                })
                                .collect();
                            if !hit_indices.is_empty() {
                                // One undo step covers the full eraser drag.
                                if !state.annotation_erase_changed {
                                    on_before_change();
                                    state.annotation_erase_changed = true;
                                }
                                let mut index = 0;
                                project_annotations.retain(|_| {
                                    let keep = !hit_indices.contains(&index);
                                    index += 1;
                                    keep
                                });
                                on_note_changed();
                            }
                        } else if ui.input(|i| i.pointer.primary_down()) {
                            if let Some(ref mut stroke) = state.active_drawing_stroke {
                                if state.active_annotation_start.is_some() {
                                    if let Some(last) = stroke.last_mut() {
                                        *last = (mouse_ms, midi_f);
                                    }
                                } else if let Some(last) = stroke.last() {
                                    let dt = (last.0 - mouse_ms).abs() * state.px_per_ms as f64;
                                    let dy = (last.1 - midi_f).abs() * state.row_height as f64;
                                    if dt * dt + dy * dy > 8.0 {
                                        stroke.push((mouse_ms, midi_f));
                                    }
                                }
                            }
                        } else if ui.input(|i| i.pointer.primary_released()) {
                            state.annotation_erase_changed = false;
                            if let Some(start) = state.active_annotation_start.take() {
                                let end = state.active_drawing_stroke.take()
                                    .and_then(|points| points.last().copied())
                                    .unwrap_or(start);
                                let shape = match state.active_annotation_tool {
                                    crate::gui::types::AnnotationSubTool::Line => Some(crate::project::model::AnnotationShape::Line),
                                    crate::gui::types::AnnotationSubTool::Rectangle => Some(crate::project::model::AnnotationShape::Rectangle),
                                    crate::gui::types::AnnotationSubTool::Ellipse => Some(crate::project::model::AnnotationShape::Ellipse),
                                    _ => None,
                                };
                                if let Some(shape) = shape {
                                    on_before_change();
                                    let now_ms = ui.input(|i| i.time) * 1000.0;
                                    project_annotations.push(crate::project::model::UPianoRollAnnotation {
                                        id: format!("geometry_{}", now_ms as u64),
                                        track_index: None,
                                        kind: crate::project::model::AnnotationKind::Geometry {
                                            start, end, color: state.active_annotation_color,
                                            width: state.active_annotation_width, shape, filled: false,
                                        },
                                        created_at_ms: now_ms,
                                    });
                                    on_note_changed();
                                }
                            } else if let Some(stroke) = state.active_drawing_stroke.take() {
                                if stroke.len() >= 2 {
                                    on_before_change();
                                    let now_ms = ui.input(|i| i.time) * 1000.0;
                                    let is_highlighter = matches!(state.active_annotation_tool,
                                        crate::gui::types::AnnotationSubTool::Highlighter);
                                    project_annotations.push(crate::project::model::UPianoRollAnnotation {
                                        id: format!("ann_{}", now_ms as u64),
                                        track_index: None,
                                        kind: crate::project::model::AnnotationKind::Drawing {
                                            points: stroke, color: state.active_annotation_color,
                                            width: state.active_annotation_width, is_highlighter,
                                        },
                                        created_at_ms: now_ms,
                                    });
                                    on_note_changed();
                                }
                            }
                        }
                    }
                    _ => {}
                }

                if let Some(mpos) = mouse_interact_pos {
                    if !interacted_with_note_or_ui
                        && state.dragging_note_idx.is_none()
                        && mpos.x > rect.min.x + keyboard_width
                        && mpos.y > grid_start_y
                        && mpos.y < grid_end_y
                        && ui.input(|i| i.pointer.secondary_clicked())
                    {
                        state.context_menu_note_idx = None;
                        state.context_menu_pos = Some(mpos);
                        state.context_menu_hovered_category = None;
                    }
                }
            }
        }

        if let Some(ref dragged_alias) = phoneme_state.dragged_phoneme.clone() {
            if let Some(mpos) = mouse_interact_pos {
                let is_hovering_canvas = response.hovered() && ui.clip_rect().contains(mpos);
                if is_hovering_canvas
                    && mpos.x > rect.min.x + keyboard_width
                    && mpos.y > grid_start_y
                    && mpos.y < grid_end_y
                {
                    let key_idx = ((mpos.y - grid_start_y) / state.row_height).floor() as u8;
                    let hover_midi = (state.max_midi.saturating_sub(key_idx))
                        .clamp(state.min_midi, state.max_midi);

                    let y_top = grid_start_y
                        + (state.max_midi - hover_midi) as f32 * state.row_height
                        + 2.0;
                    let y_bottom = y_top + state.row_height - 4.0;
                    let hover_rect = Rect::from_min_max(
                        Pos2::new(rect.min.x + keyboard_width, y_top),
                        Pos2::new(rect.max.x, y_bottom),
                    );

                    painter.rect_filled(
                        hover_rect,
                        Rounding::ZERO,
                        theme.c32_alpha(theme.accent_color, 0.08),
                    );
                    painter.rect_stroke(
                        hover_rect,
                        Rounding::ZERO,
                        Stroke::new(1.0_f32, theme.c32_alpha(theme.accent_color, 0.62)),
                    );

                    if !ui.input(|i| i.pointer.primary_down()) {
                        let mut dropped_on_note = false;
                        for (idx, note) in notes.iter_mut().enumerate() {
                            let note_midi = note.midi_key();
                            let k_i = (state.max_midi - note_midi) as f32;
                            let n_yt = grid_start_y + k_i * state.row_height + 2.0;
                            let n_yb = n_yt + state.row_height - 4.0;
                            let n_xs = rect.min.x
                                + keyboard_width
                                + (note.position_ms * state.px_per_ms as f64) as f32;
                            let n_xe = n_xs + (note.duration_ms * state.px_per_ms as f64) as f32;
                            let n_rect =
                                Rect::from_min_max(Pos2::new(n_xs, n_yt), Pos2::new(n_xe, n_yb));

                            if n_rect.contains(mpos) {
                                note.lyric = dragged_alias.clone();
                                state.selected_note_index = Some(idx);
                                dropped_on_note = true;
                                break;
                            }
                        }

                        if !dropped_on_note {
                            let click_x = mpos.x - (rect.min.x + keyboard_width);
                            let raw_start_ms = (click_x / state.px_per_ms) as f64;
                            let drop_start_ms = apply_snap_with_zoom(
                                raw_start_ms,
                                snap_option,
                                bpm,
                                state.px_per_ms,
                            )
                            .max(0.0);
                            let new_note = UNote::new(
                                dragged_alias,
                                midi_to_note_name(hover_midi),
                                drop_start_ms,
                                400.0,
                            );
                            notes.push(new_note);
                            state.selected_note_index = Some(notes.len() - 1);
                        }

                        let freq = midi_to_freq(hover_midi as f64);
                        on_preview_freq(freq);
                        on_note_changed();
                        phoneme_state.dragged_phoneme = None;
                    }
                }
            }

            if !ui.input(|i| i.pointer.primary_down()) {
                phoneme_state.dragged_phoneme = None;
            }
        }

        let sticky_key_x = rect.min.x.max(visible_clip.min.x);
        let keys_y_min = visible_clip.min.y.max(grid_start_y);
        let keys_y_max = visible_clip.max.y.min(grid_end_y);

        // Renderiza as anotações do projeto e o traço ativo
        annotations::draw_annotations(
            &painter,
            visible_clip,
            project_annotations,
            state,
            rect.min,
            keyboard_width,
            0.0,
            state.px_per_ms,
            grid_start_y,
            state.max_midi,
            state.row_height,
        );

        // Se o loop estiver ativo ou os pins sendo arrastados, desenha linhas guia verticais pelo grid
        if state.dragging_loop_pin_in
            || state.dragging_loop_pin_out
            || state.dragging_loop_window
            || state.loop_enabled
        {
            let loop_in_x =
                rect.min.x + keyboard_width + (state.loop_start_ms * state.px_per_ms as f64) as f32;
            let loop_out_x =
                rect.min.x + keyboard_width + (state.loop_end_ms * state.px_per_ms as f64) as f32;
            let is_dragging = state.dragging_loop_pin_in
                || state.dragging_loop_pin_out
                || state.dragging_loop_window;
            let guide_color = if state.loop_enabled {
                theme.c32_alpha(
                    theme.semantic.loop_region,
                    if is_dragging { 0.85 } else { 0.22 },
                )
            } else {
                theme.c32_alpha(theme.text_muted, 0.20)
            };

            if loop_in_x >= sticky_key_x + keyboard_width && loop_in_x <= visible_clip.max.x {
                painter.line_segment(
                    [
                        Pos2::new(loop_in_x, keys_y_min),
                        Pos2::new(loop_in_x, keys_y_max),
                    ],
                    Stroke::new(if is_dragging { 1.5_f32 } else { 1.0_f32 }, guide_color),
                );
            }
            if loop_out_x >= sticky_key_x + keyboard_width && loop_out_x <= visible_clip.max.x {
                painter.line_segment(
                    [
                        Pos2::new(loop_out_x, keys_y_min),
                        Pos2::new(loop_out_x, keys_y_max),
                    ],
                    Stroke::new(if is_dragging { 1.5_f32 } else { 1.0_f32 }, guide_color),
                );
            }
        }

        grid::draw_piano_keys(
            &painter,
            ui,
            state,
            theme,
            rect,
            visible_clip,
            keyboard_width,
            grid_start_y,
            grid_end_y,
            first_visible_key,
            last_visible_key,
            response.hovered(),
            on_preview_freq,
        );

        let playhead_x =
            rect.min.x + keyboard_width + (state.playhead_ms * state.px_per_ms as f64) as f32;
        if playhead_x >= sticky_key_x + keyboard_width && playhead_x <= visible_clip.max.x {
            let handle_points = vec![
                Pos2::new(playhead_x - 3.5, keys_y_min + 1.0),
                Pos2::new(playhead_x + 3.5, keys_y_min + 1.0),
                Pos2::new(playhead_x, keys_y_min + 9.0),
            ];
            painter.add(egui::Shape::convex_polygon(
                handle_points,
                theme.playhead_c32(),
                Stroke::new(0.8_f32, theme.text_primary_c32()),
            ));

            painter.line_segment(
                [
                    Pos2::new(playhead_x, keys_y_min),
                    Pos2::new(playhead_x, keys_y_max),
                ],
                Stroke::new(1.5_f32, theme.playhead_c32()),
            );
        }
    });
    if !is_mod_zoom
        && !state.is_scrubbing_ruler
        && !is_middle_panning
        && !state.is_edge_autoscrolling
        && state.marquee_start.is_none()
        && state.dragging_note_idx.is_none()
        && !state.minimap_navigation_active
        && state.minimap_drag_scroll_origin.is_none()
    {
        if !state.is_playing || state.horizontal_follow_user_override {
            state.horizontal_scroll_offset = scroll_output.state.offset.x;
        }
        if !state.is_playing || state.vertical_follow_user_override {
            state.vertical_scroll_offset = scroll_output.state.offset.y;
        }
    }
    state.minimap_navigation_active = false;
    state.is_edge_autoscrolling = false;

    processed_waveform::draw(
        ui,
        notes.as_slice(),
        state,
        scroll_output.inner_rect,
        keyboard_width,
        timeline_scroll_x,
        theme,
        animation_policy,
        ruler_rect,
        bpm,
        lang,
        on_playhead_scrubbed,
    );

    context_menu::draw(
        ui,
        notes,
        state,
        theme,
        lang,
        on_before_change,
        on_note_changed,
    );

    note_properties::draw(ui, notes, state, theme, lang, on_note_changed);
}
