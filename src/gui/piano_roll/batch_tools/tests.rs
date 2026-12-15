use super::*;
use crate::project::model::{UExpressionPoint, UPhonemeOverride, UPitchBendPoint};

fn session(action: Action, source: Vec<UNote>, selected: &[usize]) -> Session {
    Session {
        action,
        source,
        context: Context {
            selected: selected.to_vec(),
            focus: selected.first().copied(),
            part: Some(0),
            scale: MusicalScale::Major,
            root: 0,
            min_midi: 12,
            max_midi: 120,
        },
        parameters: Parameters::default(),
    }
}

fn phrase() -> Vec<UNote> {
    vec![
        UNote::new("a", "C4", 100.0, 100.0),
        UNote::new("e", "D4", 300.0, 100.0),
        UNote::new("i", "E4", 700.0, 100.0),
    ]
}

#[test]
fn repeated_phrase_preserves_note_data_and_selects_copies() {
    let mut source = phrase();
    source[0].vibrato.length_pct = 40.0;
    source[0].phoneme_overrides.push(UPhonemeOverride {
        index: 0,
        phoneme: Some("- a".into()),
        ..Default::default()
    });
    let original = source.clone();
    let preview = build_preview(&session(Action::Repeat, source, &[0, 1])).unwrap();
    assert_eq!(preview.source, original);
    assert_eq!(preview.result.len(), 5);
    assert_eq!(preview.selected_after, [2, 3]);
    assert_eq!(preview.focus_after, Some(2));
    assert_eq!(preview.result[2].position_ms, 400.0);
    assert_eq!(preview.result[3].position_ms, 600.0);
    let mut shifted = preview.result[2].clone();
    shifted.position_ms = original[0].position_ms;
    assert_eq!(shifted, original[0]);
    assert_eq!(preview.result[4], original[2]);
}

#[test]
fn stretch_scales_authored_time_but_preserves_lyrics_and_levels() {
    let mut notes = phrase();
    notes[0].pitch_bend.points.push(UPitchBendPoint {
        time_offset_ms: -30.0,
        pitch_offset_cents: 50.0,
        shape: "s".into(),
    });
    notes[0].expressions.dynamics_curve.push(UExpressionPoint {
        time_offset_ms: 20.0,
        value: -20.0,
    });
    notes[0].phoneme_durations_ms = vec![25.0, 75.0];
    notes[0].phoneme_overrides.push(UPhonemeOverride {
        index: 0,
        offset_ms: Some(-10.0),
        volume: Some(125.0),
        ..Default::default()
    });
    let mut operation = session(Action::Stretch, notes.clone(), &[0, 1]);
    operation.parameters.percent = 200.0;
    let preview = build_preview(&operation).unwrap();
    assert_eq!(preview.result[0].position_ms, 100.0);
    assert_eq!(preview.result[1].position_ms, 500.0);
    assert_eq!(preview.result[0].duration_ms, 200.0);
    assert_eq!(preview.result[0].pitch_bend.points[0].time_offset_ms, -60.0);
    assert_eq!(
        preview.result[0].expressions.dynamics_curve[0].time_offset_ms,
        40.0
    );
    assert_eq!(preview.result[0].expressions.dynamics_curve[0].value, -20.0);
    assert_eq!(preview.result[0].phoneme_durations_ms, [50.0, 150.0]);
    assert_eq!(
        preview.result[0].phoneme_overrides[0].offset_ms,
        Some(-20.0)
    );
    assert_eq!(preview.result[0].phoneme_overrides[0].volume, Some(125.0));
    assert_eq!(preview.result[2], notes[2]);
    assert_eq!(operation.source, notes);
}

#[test]
fn arpeggio_and_strum_group_chords_and_preserve_durations() {
    let notes = vec![
        UNote::new("a", "G4", 100.0, 250.0),
        UNote::new("e", "C4", 100.0, 250.0),
        UNote::new("i", "E4", 100.0, 250.0),
        UNote::new("u", "C4", 800.0, 100.0),
    ];
    for (action, delay) in [(Action::Arpeggiate, 125.0), (Action::Strum, 25.0)] {
        let mut operation = session(action, notes.clone(), &[0, 1, 2, 3]);
        let preview = build_preview(&operation).unwrap();
        let onset = |lyric: &str| {
            preview
                .result
                .iter()
                .find(|n| n.lyric == lyric)
                .unwrap()
                .position_ms
        };
        assert_eq!(onset("e"), 100.0);
        assert_eq!(onset("i"), 100.0 + delay);
        assert_eq!(onset("a"), 100.0 + delay * 2.0);
        assert_eq!(preview.result[3], notes[3]);
        assert!(preview
            .result
            .windows(2)
            .all(|notes| notes[0].position_ms <= notes[1].position_ms));
        assert_eq!(preview.result[0].duration_ms, 250.0);
        operation.parameters.descending = true;
        let down = build_preview(&operation).unwrap();
        assert_eq!(down.result[0].lyric, "a");
        assert_eq!(down.result[0].position_ms, 100.0);
        // Selection follows identity even when note order changes.
        assert_eq!(down.focus_after, Some(0));
    }
}

#[test]
fn scale_ties_choose_lower_pitch_without_changing_other_data() {
    let notes = vec![UNote::new("a", "C#4", 100.0, 500.0)];
    let preview = build_preview(&session(Action::Scale, notes.clone(), &[0])).unwrap();
    assert_eq!(preview.result[0].pitch, "C4");
    let mut restored = preview.result[0].clone();
    restored.pitch = notes[0].pitch.clone();
    assert_eq!(restored, notes[0]);
}

#[test]
fn pitch_and_vibrato_copy_are_independent_and_do_not_change_source() {
    let mut notes = phrase();
    notes[1].duration_ms = 200.0;
    notes[0].pitch_bend.points = vec![UPitchBendPoint {
        time_offset_ms: 50.0,
        pitch_offset_cents: -80.0,
        shape: "s".into(),
    }]
    .into();
    notes[0].vibrato.length_pct = 60.0;
    notes[1].vibrato.depth_cents = 70.0;
    let pitch = build_preview(&session(Action::CopyPitch, notes.clone(), &[0, 1])).unwrap();
    assert_eq!(pitch.result[0], notes[0]);
    assert_eq!(pitch.result[1].pitch_bend.points[0].time_offset_ms, 100.0);
    assert_eq!(
        pitch.result[1].pitch_bend.points[0].pitch_offset_cents,
        -80.0
    );
    assert_eq!(pitch.result[1].vibrato, notes[1].vibrato);
    let vibrato = build_preview(&session(Action::CopyVibrato, notes.clone(), &[0, 1])).unwrap();
    assert_eq!(vibrato.result[1].vibrato, notes[0].vibrato);
    assert_eq!(vibrato.result[1].pitch_bend, notes[1].pitch_bend);
}

#[test]
fn dynamics_ramp_follows_time_and_shifts_curves_and_overrides() {
    let mut notes = phrase();
    notes[0].expressions.dynamics_curve = vec![UExpressionPoint {
        time_offset_ms: 10.0,
        value: 20.0,
    }];
    notes[0].phoneme_overrides.push(UPhonemeOverride {
        index: 0,
        dynamics: Some(10.0),
        ..Default::default()
    });
    let mut operation = session(Action::DynamicsRamp, notes, &[0, 1, 2]);
    operation.parameters.start_db = -6.0;
    operation.parameters.end_db = 0.0;
    let preview = build_preview(&operation).unwrap();
    assert_eq!(preview.result[0].expressions.dynamics, -60.0);
    assert_eq!(preview.result[1].expressions.dynamics, -40.0);
    assert_eq!(preview.result[2].expressions.dynamics, 0.0);
    assert_eq!(preview.result[0].expressions.dynamics_curve[0].value, -40.0);
    assert_eq!(preview.result[0].phoneme_overrides[0].dynamics, Some(-50.0));
}

#[test]
fn distribution_anchors_ends_and_alignment_uses_focus() {
    let notes = phrase();
    let distributed =
        build_preview(&session(Action::Distribute, notes.clone(), &[0, 1, 2])).unwrap();
    assert_eq!(distributed.result[0].position_ms, 100.0);
    assert_eq!(distributed.result[1].position_ms, 400.0);
    assert_eq!(distributed.result[2].position_ms, 700.0);
    let mut operation = session(Action::AlignStarts, notes.clone(), &[0, 1]);
    operation.context.focus = Some(1);
    let aligned = build_preview(&operation).unwrap();
    assert_eq!(aligned.result[0].position_ms, 300.0);
    assert_eq!(aligned.result[0].duration_ms, notes[0].duration_ms);
    assert_eq!(aligned.result[2], notes[2]);
}

#[test]
fn detects_new_collisions_and_rejects_missing_selection() {
    let notes = vec![
        UNote::new("a", "C4", 100.0, 100.0),
        UNote::new("b", "D4", 200.0, 100.0),
    ];
    let preview = build_preview(&session(Action::Repeat, notes.clone(), &[0])).unwrap();
    assert_eq!(preview.collisions, 1);
    let empty = session(Action::Repeat, notes.clone(), &[]);
    for action in Action::ALL {
        assert!(!enabled(action, &notes, &empty.context));
    }
    assert!(build_preview(&empty).is_err());
}

fn toolbar_frame(
    ctx: &egui::Context,
    notes: &[UNote],
    state: &mut PianoRollState,
    width: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 720.0))),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draw_toolbar(
                    ui,
                    notes,
                    state,
                    &ThemeConfig::default(),
                    AppLanguage::EnUs,
                    125.0,
                )
            });
        },
    )
}

#[test]
fn toolbar_exposes_all_twelve_actions_and_selection_buttons_work() {
    for width in [640.0, 1280.0, 1920.0] {
        let ctx = egui::Context::default();
        let notes = vec![
            UNote::new("a", "C4", 100.0, 100.0),
            UNote::new("e", "C4", 300.0, 100.0),
            UNote::new("i", "D4", 500.0, 100.0),
        ];
        let mut state = PianoRollState::default();
        state.selected_note_indices.insert(0);
        state.selected_note_index = Some(0);
        toolbar_frame(&ctx, &notes, &mut state, width, vec![]);
        let output = toolbar_frame(&ctx, &notes, &mut state, width, vec![]);
        let texts: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some((
                    text.galley.text().to_owned(),
                    Rect::from_min_size(text.pos, text.galley.size()),
                )),
                _ => None,
            })
            .collect();
        for action in Action::ALL {
            let (_, rect) = texts
                .iter()
                .find(|(text, _)| text == action.label(AppLanguage::EnUs))
                .expect("every action is visible");
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "button clipped: {rect:?}"
            );
        }
        for (label, expected) in [("Same pitch", vec![0, 1]), ("Invert selection", vec![2])] {
            let pos = texts
                .iter()
                .find(|(text, _)| text == label)
                .unwrap()
                .1
                .center();
            let event = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            toolbar_frame(
                &ctx,
                &notes,
                &mut state,
                width,
                vec![egui::Event::PointerMoved(pos), event(true)],
            );
            toolbar_frame(&ctx, &notes, &mut state, width, vec![event(false)]);
            let mut actual: Vec<_> = state.selected_note_indices.iter().copied().collect();
            actual.sort();
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn batch_strip_is_hidden_without_selection_and_shown_with_one() {
    let ctx = egui::Context::default();
    let notes = phrase();
    let mut state = PianoRollState::default();
    let visible_texts = |output: &egui::FullOutput| -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    };
    toolbar_frame(&ctx, &notes, &mut state, 1280.0, vec![]);
    let empty = toolbar_frame(&ctx, &notes, &mut state, 1280.0, vec![]);
    assert!(
        !visible_texts(&empty)
            .iter()
            .any(|text| text == Action::Repeat.label(AppLanguage::EnUs)),
        "batch strip must not take space without a selection"
    );

    state.selected_note_indices.insert(1);
    state.selected_note_index = Some(1);
    toolbar_frame(&ctx, &notes, &mut state, 1280.0, vec![]);
    let selected = toolbar_frame(&ctx, &notes, &mut state, 1280.0, vec![]);
    let texts = visible_texts(&selected);
    assert!(texts
        .iter()
        .any(|text| text == Action::Repeat.label(AppLanguage::EnUs)));
    assert!(texts.iter().any(|text| text == "BATCH · 1"));
}

#[test]
fn transformed_notes_roundtrip_aps_ustx_and_one_undo_step() {
    let mut source = phrase();
    source[0].vibrato.length_pct = 50.0;
    source[0].pitch_bend.points = vec![UPitchBendPoint {
        time_offset_ms: 20.0,
        pitch_offset_cents: 35.0,
        shape: "s".into(),
    }]
    .into();
    let mut operation = session(Action::Stretch, source.clone(), &[0, 1]);
    operation.parameters.percent = 150.0;
    let preview = build_preview(&operation).unwrap();
    let mut project = crate::project::model::UProject::default();
    project.parts[0].notes = source.into();
    let before = project.clone();
    let mut history = crate::gui::history::UndoManager::default();
    history.push_state(before.clone());
    project.parts[0].notes = preview.result.into();
    let after = project.clone();
    let undone = history.undo(project).unwrap();
    assert_eq!(undone, before);
    assert_eq!(history.redo(undone).unwrap(), after);
    let dir = tempfile::tempdir().unwrap();
    let aps = dir.path().join("transformed.aps");
    crate::formats::ApsFormat::save_file(&after, &aps).unwrap();
    let loaded = crate::formats::ApsFormat::load_file(&aps).unwrap();
    assert_eq!(loaded.parts[0].notes, after.parts[0].notes);
    let ustx = dir.path().join("transformed.ustx");
    crate::formats::UstxFormat::save_file(&after, &ustx).unwrap();
    let exported = crate::formats::UstxFormat::load_file(&ustx).unwrap();
    assert!((exported.parts[0].notes[0].vibrato.length_pct - 50.0).abs() < 0.01);
    assert!(!exported.parts[0].notes[0].pitch_bend.points.is_empty());
}

#[test]
fn preview_is_temporary_and_cancels_when_selection_changes() {
    let ctx = egui::Context::default();
    let notes = phrase();
    let original = notes.clone();
    let mut state = PianoRollState::default();
    state.selected_note_indices = [0, 1].into_iter().collect();
    state.selected_note_index = Some(0);
    toolbar_frame(&ctx, &notes, &mut state, 1280.0, vec![]);
    let output = toolbar_frame(&ctx, &notes, &mut state, 1280.0, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Repeat" => {
                Some(Rect::from_min_size(text.pos, text.galley.size()).center())
            }
            _ => None,
        })
        .unwrap();
    let event = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    toolbar_frame(
        &ctx,
        &notes,
        &mut state,
        1280.0,
        vec![egui::Event::PointerMoved(pos), event(true)],
    );
    toolbar_frame(&ctx, &notes, &mut state, 1280.0, vec![event(false)]);
    assert!(state
        .batch_tools
        .preview
        .as_ref()
        .is_some_and(|preview| preview.result.len() > notes.len()));
    assert!(state.batch_tools.pending.is_none());
    assert_eq!(notes, original);
    state.selected_note_indices = [2].into_iter().collect();
    state.selected_note_index = Some(2);
    toolbar_frame(&ctx, &notes, &mut state, 1280.0, vec![]);
    assert!(state.batch_tools.preview.is_none());
    assert!(state.batch_tools.session.is_none());
}

#[test]
fn stretched_phrase_renders_with_world_at_the_preview_duration() {
    use crate::drivers::{NativeWavtoolDriver, NativeWorldResamplerDriver};
    use crate::renderer::{RenderOptions, TrackRenderer};
    let dir = tempfile::tempdir().unwrap();
    let sample_rate = 44100;
    let samples: Vec<_> = (0..sample_rate)
        .map(|i| {
            let phase = i as f32 * std::f32::consts::TAU * 261.63 / sample_rate as f32;
            phase.sin() * 0.25 + (phase * 2.0).sin() * 0.1
        })
        .collect();
    TrackRenderer::save_wav_samples(dir.path().join("a.wav"), &samples, sample_rate).unwrap();
    std::fs::write(dir.path().join("oto.ini"), "a.wav=a,0,50,-800,0,0\n").unwrap();
    let bank = crate::oto::Voicebank::new(dir.path()).unwrap();
    let notes = vec![UNote::new("a", "C4", 100.0, 250.0)];
    let mut operation = session(Action::Stretch, notes.clone(), &[0]);
    operation.parameters.percent = 200.0;
    let preview = build_preview(&operation).unwrap();
    assert_eq!(
        preview.result[0].position_ms + preview.result[0].duration_ms,
        600.0
    );
    let options = RenderOptions {
        phonemizer_mode: crate::phonemizer::PhonemizerMode::None,
        ..Default::default()
    };
    let render = |notes: &[UNote]| {
        TrackRenderer::render_track_with_drivers(
            notes,
            &bank,
            sample_rate,
            120.0,
            &NativeWorldResamplerDriver,
            &NativeWavtoolDriver,
            Some(&options),
        )
    };
    let original = render(&notes);
    let stretched = render(&preview.result);
    assert!(stretched.len() >= original.len() + sample_rate as usize / 5);
    assert!(stretched.iter().all(|sample| sample.is_finite()));
    let window =
        &stretched[(0.45 * sample_rate as f64) as usize..(0.50 * sample_rate as f64) as usize];
    let rms =
        (window.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / window.len() as f64).sqrt();
    assert!(
        rms > 0.001,
        "stretched vowel must remain audible at 450–500 ms; RMS={rms}"
    );
}

#[test]
fn history_restore_discards_indexed_selection_and_preview() {
    let notes = phrase();
    let mut state = PianoRollState::default();
    state.selected_note_indices = [2, 3].into_iter().collect();
    state.selected_note_index = Some(2);
    state.editing_phoneme_index = Some((2, 0));
    state.vibrato_popover_note_idx = Some(2);
    state.batch_tools.preview = Some(build_preview(&session(Action::Repeat, notes, &[0])).unwrap());
    state.reset_after_history_restore();
    assert!(state.selected_note_indices.is_empty());
    assert!(state.selected_note_index.is_none());
    assert!(state.editing_phoneme_index.is_none());
    assert!(state.vibrato_popover_note_idx.is_none());
    assert!(state.batch_tools.preview.is_none());
}
