use super::*;

#[test]
fn base_pitch_line_joins_adjacent_notes_and_breaks_across_gaps() {
    let mut segments = Vec::new();
    let mut current = Vec::new();
    append_base_pitch_segment(
        &mut segments,
        &mut current,
        vec![Pos2::new(0.0, 10.0), Pos2::new(10.0, 10.0)],
        false,
    );
    append_base_pitch_segment(
        &mut segments,
        &mut current,
        vec![Pos2::new(12.0, 30.0), Pos2::new(20.0, 30.0)],
        true,
    );
    assert!(segments.is_empty());
    assert_eq!(current.len(), 4);
    assert_eq!(current[1], Pos2::new(10.0, 10.0));
    assert_eq!(current[2], Pos2::new(12.0, 30.0));

    append_base_pitch_segment(
        &mut segments,
        &mut current,
        vec![Pos2::new(28.0, 10.0), Pos2::new(38.0, 10.0)],
        false,
    );
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].len(), 4);
    assert_eq!(current.len(), 2);
}

fn frame(
    ctx: &egui::Context,
    state: &mut PianoRollState,
    notes: &mut Vec<UNote>,
    time: f64,
    events: Vec<egui::Event>,
) -> (usize, usize) {
    frame_with_top_inset(ctx, state, notes, time, events, 0.0)
}

fn frame_with_top_inset(
    ctx: &egui::Context,
    state: &mut PianoRollState,
    notes: &mut Vec<UNote>,
    time: f64,
    events: Vec<egui::Event>,
    top_inset: f32,
) -> (usize, usize) {
    let mut before = 0;
    let mut changed = 0;
    let mut shared_notes = crate::project::SharedVec::from(std::mem::take(notes));
    let mut shared_annotations = crate::project::SharedVec::new();
    let output = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_space(top_inset);
                draw_piano_roll(
                    ui,
                    &mut shared_notes,
                    None,
                    &[],
                    0.0,
                    &[],
                    &[],
                    &mut shared_annotations,
                    state,
                    &ThemeConfig::default(),
                    None,
                    &mut PhonemePaletteState::default(),
                    GridSnapOption::Freeform,
                    120.0,
                    4,
                    4,
                    crate::phonemizer::PhonemizerMode::default(),
                    None,
                    crate::config::AppLanguage::PtBr,
                    TimelinePlaybackStatus::default(),
                    "",
                    &mut |_| {},
                    &mut || before += 1,
                    &mut || changed += 1,
                    &mut |_| {},
                );
            });
        },
    );
    // Include tessellation: scrolling regenerates the mesh as well as widgets.
    let _ = ctx.tessellate(output.shapes, output.pixels_per_point);
    *notes = shared_notes.into_vec();
    (before, changed)
}

#[test]
#[ignore = "manual playback-follow performance comparison"]
fn profile_playback_follow() {
    use crate::gui::frame_telemetry::{FramePhase, FrameTelemetryCollector};
    for playing in [false, true] {
        for (horizontal, vertical) in [(false, false), (true, false), (false, true), (true, true)] {
            let ctx = egui::Context::default();
            let mut state = PianoRollState {
                is_playing: playing,
                auto_scroll_mode: if horizontal {
                    AutoScrollMode::StationaryCursor
                } else {
                    AutoScrollMode::Off
                },
                vertical_pitch_follow: vertical,
                ..Default::default()
            };
            let mut notes: Vec<_> = (0..1500)
                .map(|i| {
                    UNote::new(
                        "ka",
                        midi_to_note_name(55 + (i % 24) as u8),
                        i as f64 * 300.0,
                        250.0,
                    )
                })
                .collect();
            let mut samples = FrameTelemetryCollector::default();
            for step in 0..150 {
                state.playhead_ms = 3000.0
                    + if playing {
                        step as f64 * (1000.0 / 60.0)
                    } else {
                        0.0
                    };
                let start = std::time::Instant::now();
                frame(&ctx, &mut state, &mut notes, step as f64 / 60.0, vec![]);
                if step >= 20 {
                    samples
                        .record_phase(FramePhase::Playback, start.elapsed().as_secs_f32() * 1000.0);
                }
            }
            eprintln!(
                "playing={playing} follow H={horizontal} V={vertical}: {:?}",
                samples.stats(FramePhase::Playback)
            );
        }
    }
}

#[test]
fn follow_options_leave_stopped_viewport_unchanged() {
    let ctx = egui::Context::default();
    let mut state = PianoRollState::default();
    let mut notes = vec![UNote::new("ka", "C4", 0.0, 500.0)];
    frame(&ctx, &mut state, &mut notes, 0.0, vec![]);
    frame(&ctx, &mut state, &mut notes, 0.02, vec![]);
    let offset = (state.horizontal_scroll_offset, state.vertical_scroll_offset);
    let mut time = 0.1;
    for horizontal in [
        AutoScrollMode::Off,
        AutoScrollMode::PageScroll,
        AutoScrollMode::StationaryCursor,
    ] {
        for vertical in [false, true] {
            state.auto_scroll_mode = horizontal;
            state.vertical_pitch_follow = vertical;
            for _ in 0..20 {
                frame(&ctx, &mut state, &mut notes, time, vec![]);
                time += 1.0 / 60.0;
                assert_eq!(
                    (state.horizontal_scroll_offset, state.vertical_scroll_offset),
                    offset
                );
                assert!(!state.is_playing);
            }
        }
    }
}

fn button(pos: Pos2, pressed: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        },
    ]
}

#[test]
fn first_pencil_drag_keeps_duration_and_commits_outside_canvas() {
    let ctx = egui::Context::default();
    let mut state = PianoRollState {
        active_tool: EditTool::Pencil,
        ..Default::default()
    };
    let mut notes = Vec::new();
    frame(&ctx, &mut state, &mut notes, 0.0, vec![]);
    frame(&ctx, &mut state, &mut notes, 0.02, vec![]);
    let start = Pos2::new(200.0, 220.0);
    assert_eq!(
        frame(&ctx, &mut state, &mut notes, 0.1, button(start, true)),
        (1, 0)
    );
    assert_eq!(notes.len(), 1);
    let offset = state.vertical_scroll_offset;
    let end = Pos2::new(400.0, 230.0);
    frame(
        &ctx,
        &mut state,
        &mut notes,
        0.2,
        vec![egui::Event::PointerMoved(end)],
    );
    assert!((notes[0].duration_ms - 800.0).abs() < 0.01);
    assert_eq!(state.vertical_scroll_offset, offset);
    // A release over the ruler still completes the same transaction.
    let outside = Pos2::new(400.0, 0.0);
    assert_eq!(
        frame(&ctx, &mut state, &mut notes, 0.3, button(outside, false)),
        (0, 1)
    );
    assert_eq!(state.creating_note_idx, None);
    assert_eq!(state.drag_start_pos, None);
    assert!((notes[0].duration_ms - 800.0).abs() < 0.01);
    assert_eq!(frame(&ctx, &mut state, &mut notes, 0.4, vec![]), (0, 0));
}

#[test]
fn entering_canvas_with_button_held_does_not_create_a_note() {
    let ctx = egui::Context::default();
    let mut state = PianoRollState {
        active_tool: EditTool::Pencil,
        ..Default::default()
    };
    let mut notes = Vec::new();
    frame(&ctx, &mut state, &mut notes, 0.0, vec![]);
    frame(
        &ctx,
        &mut state,
        &mut notes,
        0.1,
        button(Pos2::new(200.0, 0.0), true),
    );
    frame(
        &ctx,
        &mut state,
        &mut notes,
        0.2,
        vec![egui::Event::PointerMoved(Pos2::new(250.0, 220.0))],
    );
    frame(
        &ctx,
        &mut state,
        &mut notes,
        0.3,
        button(Pos2::new(250.0, 220.0), false),
    );
    assert!(notes.is_empty());
}

#[test]
fn holding_note_still_does_not_change_pitch_or_position() {
    for playing in [false, true] {
        let ctx = egui::Context::default();
        let mut state = PianoRollState {
            active_tool: EditTool::Pencil,
            ..Default::default()
        };
        let mut notes = Vec::new();
        frame(&ctx, &mut state, &mut notes, 0.0, vec![]);
        frame(&ctx, &mut state, &mut notes, 0.02, vec![]);
        frame(
            &ctx,
            &mut state,
            &mut notes,
            0.1,
            button(Pos2::new(200.0, 220.0), true),
        );
        frame(
            &ctx,
            &mut state,
            &mut notes,
            0.2,
            button(Pos2::new(400.0, 220.0), false),
        );
        state.active_tool = EditTool::Pointer;
        state.is_playing = playing;
        state.auto_scroll_mode = AutoScrollMode::Off;
        state.vertical_pitch_follow = false;
        frame(&ctx, &mut state, &mut notes, 0.8, vec![]);
        let original = (
            notes[0].midi_key(),
            notes[0].position_ms,
            notes[0].duration_ms,
        );
        let point = Pos2::new(300.0, 220.0);
        frame(&ctx, &mut state, &mut notes, 1.0, button(point, true));
        assert_eq!(state.dragging_note_idx, Some(0));
        for step in 1..60 {
            // The surrounding panels may move the canvas after selection.
            // A stationary pointer must still be a click, not a pitch edit.
            frame_with_top_inset(
                &ctx,
                &mut state,
                &mut notes,
                1.0 + step as f64 / 60.0,
                vec![],
                (step as f32 * 3.0).min(40.0),
            );
            assert_eq!(
                (
                    notes[0].midi_key(),
                    notes[0].position_ms,
                    notes[0].duration_ms
                ),
                original,
                "stationary hold changed note, playing={playing}, frame={step}"
            );
        }
        frame(&ctx, &mut state, &mut notes, 2.1, button(point, false));
        assert!(!state.note_drag_has_moved);

        // Real movement still transposes/moves the note, and returning to
        // the press position restores it without requiring another click.
        frame(&ctx, &mut state, &mut notes, 3.0, button(point, true));
        let moved = point + Vec2::new(40.0, state.row_height);
        frame(
            &ctx,
            &mut state,
            &mut notes,
            3.1,
            vec![egui::Event::PointerMoved(moved)],
        );
        assert_eq!(notes[0].midi_key(), original.0 - 1);
        assert!((notes[0].position_ms - original.1 - 160.0).abs() < 0.01);
        // Enabling camera follow during a drag must not feed back into pitch.
        state.vertical_pitch_follow = true;
        state.auto_scroll_mode = AutoScrollMode::StationaryCursor;
        for step in 1..10 {
            frame(
                &ctx,
                &mut state,
                &mut notes,
                3.1 + step as f64 / 60.0,
                vec![],
            );
            assert_eq!(notes[0].midi_key(), original.0 - 1);
            assert!((notes[0].position_ms - original.1 - 160.0).abs() < 0.01);
        }
        frame(
            &ctx,
            &mut state,
            &mut notes,
            3.4,
            vec![egui::Event::PointerMoved(point)],
        );
        assert_eq!(
            (notes[0].midi_key(), notes[0].position_ms),
            (original.0, original.1)
        );
        frame(&ctx, &mut state, &mut notes, 3.5, button(point, false));
    }
}

#[test]
fn selecting_note_keeps_scroll_and_double_click_edits_lyric() {
    let ctx = egui::Context::default();
    let mut state = PianoRollState {
        active_tool: EditTool::Pencil,
        ..Default::default()
    };
    let mut notes = Vec::new();
    frame(&ctx, &mut state, &mut notes, 0.0, vec![]);
    frame(&ctx, &mut state, &mut notes, 0.02, vec![]);
    let start = Pos2::new(200.0, 220.0);
    frame(&ctx, &mut state, &mut notes, 0.1, button(start, true));
    frame(
        &ctx,
        &mut state,
        &mut notes,
        0.2,
        button(Pos2::new(400.0, 220.0), false),
    );
    state.active_tool = EditTool::Pointer;
    state.selected_note_index = None;
    state.selected_note_indices.clear();
    frame(&ctx, &mut state, &mut notes, 0.8, vec![]);
    let offset = (state.horizontal_scroll_offset, state.vertical_scroll_offset);
    let point = Pos2::new(300.0, 220.0);
    for (time, pressed) in [(1.0, true), (1.05, false), (1.15, true), (1.20, false)] {
        frame(&ctx, &mut state, &mut notes, time, button(point, pressed));
        assert_eq!(
            (state.horizontal_scroll_offset, state.vertical_scroll_offset),
            offset
        );
    }
    assert_eq!(state.selected_note_index, Some(0));
    assert_eq!(state.editing_lyric_index, Some(0));
    // Focus is requested when the inline lyric editor is drawn on the next frame.
    for time in [1.22, 1.24] {
        frame(&ctx, &mut state, &mut notes, time, vec![]);
        assert_eq!(
            (state.horizontal_scroll_offset, state.vertical_scroll_offset),
            offset
        );
    }
}

#[test]
fn radar_click_scrubs_the_shared_playhead_while_playing() {
    let ctx = egui::Context::default();
    let mut state = PianoRollState {
        is_playing: true,
        auto_scroll_mode: crate::gui::types::AutoScrollMode::StationaryCursor,
        playhead_ms: 30_000.0,
        initial_scrolled: true,
        ..Default::default()
    };
    let mut notes = vec![UNote::new("a", "C4", 0.0, 40_000.0)];
    frame(&ctx, &mut state, &mut notes, 0.0, vec![]);

    let radar_position = Pos2::new(800.0, 15.0);
    frame(
        &ctx,
        &mut state,
        &mut notes,
        0.1,
        button(radar_position, true),
    );
    frame(
        &ctx,
        &mut state,
        &mut notes,
        0.2,
        button(radar_position, false),
    );

    assert_eq!(
        state.auto_scroll_mode,
        crate::gui::types::AutoScrollMode::StationaryCursor
    );
    assert!(state.horizontal_follow_user_override);
    assert!(state.playhead_ms > 50_000.0);
    assert!(state.horizontal_scroll_offset < 8_000.0);
}

#[test]
fn radar_drag_keeps_control_until_the_pointer_is_released() {
    let ctx = egui::Context::default();
    let mut state = PianoRollState {
        initial_scrolled: true,
        horizontal_scroll_offset: 2_000.0,
        ..Default::default()
    };
    let mut notes = vec![UNote::new("a", "C4", 0.0, 40_000.0)];
    frame(&ctx, &mut state, &mut notes, 0.0, vec![]);

    let start = Pos2::new(500.0, 15.0);
    frame(&ctx, &mut state, &mut notes, 0.1, button(start, true));
    frame(
        &ctx,
        &mut state,
        &mut notes,
        0.2,
        // Deliberately leave the radar's horizontal bounds. A captured drag
        // must still move the viewport until the button is released.
        vec![egui::Event::PointerMoved(Pos2::new(1_400.0, 15.0))],
    );
    assert!(state.horizontal_scroll_offset > 2_000.0);
    // The 70-second test canvas (40 seconds of notes plus 30 seconds of tail)
    // at the default 0.25 px/ms scale cannot be scrolled beyond 17,500 px.
    // The radar must clamp before ScrollArea does.
    assert!(state.horizontal_scroll_offset <= 17_500.0);
    frame(
        &ctx,
        &mut state,
        &mut notes,
        0.3,
        button(Pos2::new(1_400.0, 15.0), false),
    );
    assert_eq!(state.minimap_drag_scroll_origin, None);
}

#[test]
fn radar_drag_accumulates_moves_and_stays_put_when_pointer_stops() {
    for playing in [false, true] {
        let ctx = egui::Context::default();
        let mut state = PianoRollState {
            initial_scrolled: true,
            horizontal_scroll_offset: 2000.0,
            is_playing: playing,
            auto_scroll_mode: crate::gui::types::AutoScrollMode::Off,
            ..Default::default()
        };
        let mut notes = vec![UNote::new("a", "C4", 0.0, 40_000.0)];
        frame(&ctx, &mut state, &mut notes, 0.0, vec![]);
        // Start over the visible viewport rectangle, not empty radar space.
        let start = Pos2::new(190.0, 15.0);
        frame(&ctx, &mut state, &mut notes, 0.1, button(start, true));
        frame(
            &ctx,
            &mut state,
            &mut notes,
            0.2,
            vec![egui::Event::PointerMoved(Pos2::new(230.0, 15.0))],
        );
        let first = state.horizontal_scroll_offset;
        frame(
            &ctx,
            &mut state,
            &mut notes,
            0.3,
            vec![egui::Event::PointerMoved(Pos2::new(270.0, 15.0))],
        );
        let second = state.horizontal_scroll_offset;
        assert!(
            second > first + 100.0,
            "successive equal moves must continue moving the viewport"
        );
        frame(&ctx, &mut state, &mut notes, 0.4, vec![]);
        assert!(
            (state.horizontal_scroll_offset - second).abs() < 0.01,
            "holding still must not snap back"
        );
        frame(
            &ctx,
            &mut state,
            &mut notes,
            0.5,
            button(Pos2::new(270.0, 15.0), false),
        );
        frame(&ctx, &mut state, &mut notes, 0.6, vec![]);
        assert!((state.horizontal_scroll_offset - second).abs() < 0.01);
        assert!(state.minimap_drag_pointer_origin.is_none());
    }
}
