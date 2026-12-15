use super::*;
use crate::gui::KamafeuStudioApp;
use eframe::egui::{self, Event, Key, Modifiers};

fn app() -> KamafeuStudioApp {
    let mut app = crate::gui::voicebank_actions::tests::test_app();
    app.project.parts[0].notes = vec![
        crate::project::model::UNote::new("a", "C4", 100.0, 500.0),
        crate::project::model::UNote::new("e", "D4", 600.0, 500.0),
    ]
    .into();
    app.piano_roll_state.active_part_index = Some(0);
    app.piano_roll_state.show_parameters_drawer = false;
    app.piano_roll_state.show_phoneme_ruler = false;
    app.piano_roll_state.selected_note_index = Some(0);
    app.piano_roll_state.selected_note_indices.insert(0);
    app.config.layout.modular_workspace = false;
    app
}

fn frame(
    ctx: &egui::Context,
    app: &mut KamafeuStudioApp,
    time: f64,
    events: Vec<Event>,
) -> egui::FullOutput {
    let modifiers = events
        .iter()
        .find_map(|event| match event {
            Event::Key { modifiers, .. } => Some(*modifiers),
            _ => None,
        })
        .unwrap_or_default();
    ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 900.0),
            )),
            time: Some(time),
            modifiers,
            events,
            ..Default::default()
        },
        |ctx| {
            app.update_keyboard_shortcuts(ctx);
            app.update_editor_canvas(ctx);
        },
    )
}

fn key(key: Key, modifiers: Modifiers) -> Vec<Event> {
    [true, false]
        .into_iter()
        .map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
        .collect()
}

fn ctrl() -> Modifiers {
    Modifiers {
        ctrl: true,
        ..Default::default()
    }
}

fn open_inline(ctx: &egui::Context, app: &mut KamafeuStudioApp) {
    app.piano_roll_state.editing_lyric_index = Some(0);
    app.piano_roll_state.lyric_buffer = "a".into();
    app.piano_roll_state.lyric_needs_select_all = true;
    frame(ctx, app, 0.0, vec![]);
    frame(ctx, app, 0.05, vec![]);
}

#[test]
fn enter_committed_lyric_undoes_and_redoes_with_one_shortcut() {
    let ctx = egui::Context::default();
    let mut app = app();
    open_inline(&ctx, &mut app);
    frame(&ctx, &mut app, 0.1, vec![Event::Text("wrong".into())]);
    assert_eq!(app.current_notes()[0].lyric, "a");
    frame(&ctx, &mut app, 0.2, key(Key::Enter, Modifiers::default()));
    assert_eq!(app.current_notes()[0].lyric, "wrong");
    assert!(app.undo_manager.can_undo());
    frame(&ctx, &mut app, 0.3, key(Key::Z, ctrl()));
    assert_eq!(app.current_notes()[0].lyric, "a");
    frame(&ctx, &mut app, 0.4, key(Key::Y, ctrl()));
    assert_eq!(app.current_notes()[0].lyric, "wrong");
    assert_eq!(app.current_notes()[1].lyric, "e");
}

#[test]
fn tab_committed_lyric_undoes_even_with_the_next_note_focused() {
    let ctx = egui::Context::default();
    let mut app = app();
    open_inline(&ctx, &mut app);
    frame(&ctx, &mut app, 0.1, vec![Event::Text("wrong".into())]);
    frame(&ctx, &mut app, 0.2, key(Key::Tab, Modifiers::default()));
    assert_eq!(app.current_notes()[0].lyric, "wrong");
    assert_eq!(app.piano_roll_state.editing_lyric_index, Some(1));
    frame(&ctx, &mut app, 0.25, vec![]);
    frame(&ctx, &mut app, 0.3, key(Key::Z, ctrl()));
    assert_eq!(app.current_notes()[0].lyric, "a");
    assert_eq!(app.current_notes()[1].lyric, "e");
    assert_eq!(app.piano_roll_state.editing_lyric_index, None);
}

#[test]
fn ctrl_z_and_shift_z_keep_uncommitted_text_in_its_local_history() {
    let ctx = egui::Context::default();
    let mut app = app();
    // A project action exists, so the text field must take priority while dirty.
    let mut before = app.project.clone();
    before.name = "before project action".into();
    app.undo_manager.push_state(before);
    let project_name = app.project.name.clone();
    open_inline(&ctx, &mut app);
    frame(&ctx, &mut app, 0.1, vec![Event::Text("wrong".into())]);
    assert_eq!(app.piano_roll_state.lyric_buffer, "wrong");
    frame(&ctx, &mut app, 0.2, key(Key::Z, ctrl()));
    assert_eq!(app.piano_roll_state.lyric_buffer, "a");
    assert_eq!(app.project.name, project_name);
    frame(
        &ctx,
        &mut app,
        0.3,
        key(
            Key::Z,
            Modifiers {
                shift: true,
                ..ctrl()
            },
        ),
    );
    assert_eq!(app.piano_roll_state.lyric_buffer, "wrong");
    assert_eq!(app.current_notes()[0].lyric, "a");
}

#[test]
fn one_project_undo_skips_noop_snapshots_and_flushes_pending_edits() {
    let ctx = egui::Context::default();
    let mut app = app();
    let before = app.project.clone();
    app.pending_edit_snapshot = Some(before.clone());
    app.project.parts[0].notes[0].lyric = "wrong".into();
    app.undo_manager.push_state(app.project.clone());
    app.apply_project_history(&ctx, HistoryAction::Undo);
    assert_eq!(app.project, before);
    assert!(app.pending_edit_snapshot.is_none());
    assert!(app.piano_roll_state.selected_note_indices.is_empty());
    app.apply_project_history(&ctx, HistoryAction::Redo);
    assert_eq!(app.current_notes()[0].lyric, "wrong");
}

#[test]
fn cmd_z_is_supported_for_committed_project_edits() {
    let ctx = egui::Context::default();
    let mut app = app();
    app.push_history();
    app.project.parts[0].notes[0].lyric = "wrong".into();
    frame(
        &ctx,
        &mut app,
        0.1,
        key(
            Key::Z,
            Modifiers {
                command: true,
                mac_cmd: true,
                ..Default::default()
            },
        ),
    );
    assert_eq!(app.current_notes()[0].lyric, "a");
}

#[test]
fn properties_typing_gets_project_history_after_enter() {
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    let mut app = app();
    app.piano_roll_state.properties_window_for_note = Some(0);
    frame(&ctx, &mut app, 0.0, vec![]);
    let output = frame(&ctx, &mut app, 0.05, vec![]);
    let texts: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some((
                text.galley.text().to_owned(),
                egui::Rect::from_min_size(text.pos, text.galley.size()),
            )),
            _ => None,
        })
        .collect();
    let label = texts
        .iter()
        .find(|(text, _)| text == "Letra (Lyric):")
        .expect("properties label")
        .1;
    let pos = texts
        .iter()
        .find(|(text, rect)| {
            text == "a"
                && (rect.center().y - label.center().y).abs() < 8.0
                && rect.left() > label.right()
        })
        .expect("properties lyric field")
        .1
        .center();
    let click = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    frame(
        &ctx,
        &mut app,
        0.1,
        vec![Event::PointerMoved(pos), click(true)],
    );
    frame(&ctx, &mut app, 0.15, vec![click(false)]);
    frame(
        &ctx,
        &mut app,
        0.2,
        key(
            Key::A,
            Modifiers {
                command: true,
                ..Default::default()
            },
        ),
    );
    frame(&ctx, &mut app, 0.25, vec![Event::Text("wrong".into())]);
    assert_eq!(app.current_notes()[0].lyric, "wrong");
    frame(&ctx, &mut app, 0.3, key(Key::Enter, Modifiers::default()));
    assert!(app.undo_manager.can_undo());
    frame(&ctx, &mut app, 0.4, key(Key::Z, ctrl()));
    assert_eq!(app.current_notes()[0].lyric, "a");
}

#[test]
fn multiple_tab_commits_are_individually_undoable_and_redoable() {
    let ctx = egui::Context::default();
    let mut app = app();
    open_inline(&ctx, &mut app);
    frame(&ctx, &mut app, 0.1, vec![Event::Text("wrong-a".into())]);
    frame(&ctx, &mut app, 0.2, key(Key::Tab, Modifiers::default()));
    frame(&ctx, &mut app, 0.25, vec![]);
    frame(&ctx, &mut app, 0.3, vec![Event::Text("wrong-e".into())]);
    frame(&ctx, &mut app, 0.4, key(Key::Tab, Modifiers::default()));
    assert_eq!(
        app.current_notes()
            .iter()
            .map(|n| n.lyric.as_str())
            .collect::<Vec<_>>(),
        ["wrong-a", "wrong-e"]
    );
    frame(&ctx, &mut app, 0.5, key(Key::Z, ctrl()));
    assert_eq!(
        app.current_notes()
            .iter()
            .map(|n| n.lyric.as_str())
            .collect::<Vec<_>>(),
        ["wrong-a", "e"]
    );
    frame(&ctx, &mut app, 0.6, key(Key::Z, ctrl()));
    assert_eq!(
        app.current_notes()
            .iter()
            .map(|n| n.lyric.as_str())
            .collect::<Vec<_>>(),
        ["a", "e"]
    );
    frame(
        &ctx,
        &mut app,
        0.7,
        key(
            Key::Z,
            Modifiers {
                shift: true,
                ..ctrl()
            },
        ),
    );
    frame(&ctx, &mut app, 0.8, key(Key::Y, ctrl()));
    assert_eq!(
        app.current_notes()
            .iter()
            .map(|n| n.lyric.as_str())
            .collect::<Vec<_>>(),
        ["wrong-a", "wrong-e"]
    );
}

#[test]
fn track_fx_checkbox_records_an_undoable_project_change() {
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    let mut app = app();
    let before = app.project.clone();
    app.fx_rack_dialog_state.is_open = true;
    app.fx_rack_dialog_state.target_track = Some(0);
    let draw = |app: &mut KamafeuStudioApp, time, events: Vec<Event>| {
        let modifiers = events
            .iter()
            .find_map(|event| match event {
                Event::Key { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 900.0),
                )),
                time: Some(time),
                modifiers,
                events,
                ..Default::default()
            },
            |ctx| {
                app.update_keyboard_shortcuts(ctx);
                app.render_dialogs(ctx);
            },
        )
    };
    draw(&mut app, 0.0, vec![]);
    let output = draw(&mut app, 0.1, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "RACK ON" => {
                Some(egui::Rect::from_min_size(text.pos, text.galley.size()).center())
            }
            _ => None,
        })
        .expect("rack checkbox visible");
    let click = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    draw(&mut app, 0.2, vec![Event::PointerMoved(pos), click(true)]);
    draw(&mut app, 0.3, vec![click(false)]);
    assert_ne!(app.project.tracks[0].fx_rack, before.tracks[0].fx_rack);
    let after = app.project.clone();
    assert!(app.undo_manager.can_undo());
    draw(&mut app, 0.4, key(Key::Z, ctrl()));
    assert_eq!(app.project.tracks[0].fx_rack, before.tracks[0].fx_rack);
    draw(&mut app, 0.5, key(Key::Y, ctrl()));
    assert_eq!(app.project.tracks[0].fx_rack, after.tracks[0].fx_rack);
    assert_eq!(app.project.master_fx, before.master_fx);
}

#[test]
fn a_focused_button_does_not_block_project_undo() {
    let ctx = egui::Context::default();
    let mut app = app();
    app.push_history();
    app.project.parts[0].notes[0].lyric = "wrong".into();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.button("Focused button").request_focus();
        });
    });
    assert!(ctx.wants_keyboard_input());
    assert!(!text_edit_has_focus(&ctx));
    frame(&ctx, &mut app, 0.1, key(Key::Z, ctrl()));
    assert_eq!(app.current_notes()[0].lyric, "a");
}

#[test]
fn clicking_outside_commits_a_lyric_that_can_be_undone() {
    let ctx = egui::Context::default();
    let mut app = app();
    open_inline(&ctx, &mut app);
    frame(&ctx, &mut app, 0.1, vec![Event::Text("wrong".into())]);
    let pos = egui::pos2(950.0, 400.0);
    let click = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    frame(
        &ctx,
        &mut app,
        0.2,
        vec![Event::PointerMoved(pos), click(true)],
    );
    frame(&ctx, &mut app, 0.3, vec![click(false)]);
    assert_eq!(app.current_notes()[0].lyric, "wrong");
    frame(&ctx, &mut app, 0.4, key(Key::Z, ctrl()));
    assert_eq!(app.current_notes()[0].lyric, "a");
}

#[test]
fn undo_restores_the_effective_phonemizer_with_the_project() {
    let ctx = egui::Context::default();
    let mut app = app();
    app.project.phonemizer = Some(crate::phonemizer::PhonemizerMode::BasicCV);
    app.vocal_mode_params.phonemizer_mode = crate::phonemizer::PhonemizerMode::BasicCV;
    app.push_history();
    app.project.tracks[0].phonemizer = Some(crate::phonemizer::PhonemizerMode::VCV);
    app.vocal_mode_params.phonemizer_mode = crate::phonemizer::PhonemizerMode::VCV;
    app.apply_project_history(&ctx, HistoryAction::Undo);
    assert_eq!(
        app.vocal_mode_params.phonemizer_mode,
        crate::phonemizer::PhonemizerMode::BasicCV
    );
    app.apply_project_history(&ctx, HistoryAction::Redo);
    assert_eq!(
        app.vocal_mode_params.phonemizer_mode,
        crate::phonemizer::PhonemizerMode::VCV
    );
}
