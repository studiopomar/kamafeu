use crate::project::model::UProject;
use std::collections::VecDeque;

pub struct UndoManager {
    undo_stack: VecDeque<UProject>,
    redo_stack: Vec<UProject>,
    max_history: usize,
}

impl UndoManager {
    pub fn new(max_history: usize) -> Self {
        Self {
            undo_stack: VecDeque::with_capacity(max_history.clamp(1, 100)),
            redo_stack: Vec::new(),
            max_history: max_history.max(1),
        }
    }

    pub fn push_state(&mut self, current: UProject) {
        self.redo_stack.clear();
        if self.undo_stack.back() == Some(&current) {
            return;
        }
        if self.undo_stack.len() >= self.max_history {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(current);
    }

    /// Applies the configured retention limit immediately and releases old
    /// complete-project snapshots from memory.
    pub fn set_max_history(&mut self, max_history: usize) {
        self.max_history = max_history.max(1);
        while self.undo_stack.len() > self.max_history {
            self.undo_stack.pop_front();
        }
        self.undo_stack.shrink_to_fit();
        self.redo_stack.shrink_to_fit();
    }

    pub fn undo(&mut self, current: UProject) -> Option<UProject> {
        while let Some(prev) = self.undo_stack.pop_back() {
            if prev != current {
                self.redo_stack.push(current);
                return Some(prev);
            }
        }
        None
    }

    pub fn redo(&mut self, current: UProject) -> Option<UProject> {
        while let Some(next) = self.redo_stack.pop() {
            if next != current {
                self.undo_stack.push_back(current);
                return Some(next);
            }
        }
        None
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
}

impl Default for UndoManager {
    fn default() -> Self {
        Self::new(40)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryAction {
    Undo,
    Redo,
}

fn event_action(event: &eframe::egui::Event) -> Option<HistoryAction> {
    use eframe::egui::{Event, Key};
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if modifiers.alt || !(modifiers.command || modifiers.ctrl || modifiers.mac_cmd) {
        return None;
    }
    match key {
        Key::Z if modifiers.shift => Some(HistoryAction::Redo),
        Key::Z => Some(HistoryAction::Undo),
        Key::Y => Some(HistoryAction::Redo),
        _ => None,
    }
}

/// `Context::wants_keyboard_input` includes focused buttons and combo boxes.
/// Only a text editor should take priority over application history shortcuts.
pub(crate) fn text_edit_has_focus(ctx: &eframe::egui::Context) -> bool {
    ctx.memory(|memory| memory.focused())
        .and_then(|id| eframe::egui::text_edit::TextEditState::load(ctx, id))
        .is_some()
}

pub(crate) fn history_shortcut(ctx: &eframe::egui::Context) -> Option<HistoryAction> {
    ctx.input(|input| input.events.iter().find_map(event_action))
}

pub(crate) fn consume_history_shortcut(ctx: &eframe::egui::Context) {
    ctx.input_mut(|input| input.events.retain(|event| event_action(event).is_none()));
}

/// egui text widgets use the platform's logical Command modifier. Accept a
/// literal Ctrl+Z/Y on macOS as well, without changing other text shortcuts.
pub(crate) fn normalize_text_history_shortcuts(ctx: &eframe::egui::Context) {
    ctx.input_mut(|input| {
        for event in &mut input.events {
            if event_action(event).is_some() {
                if let eframe::egui::Event::Key { key, modifiers, .. } = event {
                    modifiers.command = true;
                    // egui 0.29's Command+Z branch also matches Shift+Z.
                    // Route that equivalent redo chord through Command+Y.
                    if *key == eframe::egui::Key::Z && modifiers.shift {
                        *key = eframe::egui::Key::Y;
                        modifiers.shift = false;
                    }
                }
            }
        }
    });
}

impl crate::gui::KamafeuStudioApp {
    pub(crate) fn apply_project_history(
        &mut self,
        ctx: &eframe::egui::Context,
        action: HistoryAction,
    ) {
        // A drag or native properties window can still own an uncommitted
        // snapshot. Commit it before undo instead of silently discarding it.
        if let Some(before) = self.pending_edit_snapshot.take() {
            if before != self.project {
                self.undo_manager.push_state(before);
            }
        }
        if let Some(snapshot) = self.piano_roll_state.property_project_snapshot.take() {
            self.piano_roll_state.property_edit_snapshot = None;
            if *snapshot != self.project {
                self.undo_manager.push_state(*snapshot);
            }
        }
        if let Some((index, before)) = self.piano_roll_state.property_edit_snapshot.take() {
            let mut snapshot = self.project.clone();
            if let Some(part) = self
                .piano_roll_state
                .active_part_index
                .and_then(|i| snapshot.parts.get_mut(i))
            {
                if let Some(note) = part.notes.get_mut(index) {
                    *note = before;
                }
            }
            if snapshot != self.project {
                self.undo_manager.push_state(snapshot);
            }
        }
        let restored = match action {
            HistoryAction::Undo => self.undo_manager.undo(self.project.clone()),
            HistoryAction::Redo => self.undo_manager.redo(self.project.clone()),
        };
        let Some(project) = restored else {
            self.transport_state.status_message = match action {
                HistoryAction::Undo => self
                    .config
                    .language
                    .tr("Nada para desfazer", "Nothing to undo"),
                HistoryAction::Redo => self
                    .config
                    .language
                    .tr("Nada para refazer", "Nothing to redo"),
            }
            .into();
            return;
        };
        let previous_mode = self
            .project
            .tracks
            .get(self.active_track_index)
            .and_then(|track| track.phonemizer)
            .or(self.project.phonemizer);
        self.pause_audio();
        self.project = project;
        self.active_track_index = self
            .active_track_index
            .min(self.project.tracks.len().saturating_sub(1));
        let restored_mode = self
            .project
            .tracks
            .get(self.active_track_index)
            .and_then(|track| track.phonemizer)
            .or(self.project.phonemizer);
        if restored_mode != previous_mode {
            self.vocal_mode_params.phonemizer_mode = restored_mode.unwrap_or_default();
        }
        self.last_synced_track_signature = None;
        self.transport_state.bpm = self.project.bpm;
        self.imported_phoneme_policy = self.project.imported_phoneme_policy;
        self.piano_roll_state.reset_after_history_restore();
        self.preview_waveform_cache_hash = 0;
        if let Some(cancel) = self.preview_waveform_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.preview_waveform_rx = None;
        self.preview_waveform_pending = None;
        self.piano_roll_state.waveform_rendering = false;
        ctx.memory_mut(|memory| {
            if let Some(focused) = memory.focused() {
                memory.surrender_focus(focused);
            }
        });
        self.is_dirty = true;
        self.transport_state.status_message = match action {
            HistoryAction::Undo => self.config.language.tr("Desfeito", "Undone"),
            HistoryAction::Redo => self.config.language.tr("Refeito", "Redone"),
        }
        .into();
    }
}

#[cfg(test)]
mod tests {
    use super::UndoManager;
    use crate::project::model::{UNote, UProject};

    #[test]
    fn one_creation_gesture_undoes_and_redoes_the_complete_note() {
        let before = UProject::default();
        let mut after = before.clone();
        after.parts[0]
            .notes
            .push(UNote::new("ka", "C4", 120.0, 480.0));

        let mut history = UndoManager::new(10);
        history.push_state(before);

        let undone = history.undo(after.clone()).unwrap();
        assert!(undone.parts[0].notes.is_empty());

        let redone = history.redo(undone).unwrap();
        assert_eq!(redone.parts[0].notes.len(), 1);
        assert_eq!(redone.parts[0].notes[0].duration_ms, 480.0);
    }

    #[test]
    fn duplicate_consecutive_states_are_not_pushed() {
        let state = UProject::default();
        let mut history = UndoManager::new(10);
        history.push_state(state.clone());
        assert_eq!(history.undo_stack.len(), 1);

        // Push identical state
        history.push_state(state);
        assert_eq!(history.undo_stack.len(), 1);
    }

    #[test]
    fn undo_skips_snapshots_identical_to_the_current_project() {
        let before = UProject::default();
        let mut after = before.clone();
        after.name = "edited".into();
        let mut history = UndoManager::new(10);
        history.push_state(before.clone());
        history.push_state(after.clone()); // A no-op command left this state on top.
        assert_eq!(history.undo(after.clone()), Some(before.clone()));
        assert_eq!(history.redo(before), Some(after));
    }

    #[test]
    fn a_new_edit_invalidates_redo_even_when_the_snapshot_was_deduplicated() {
        let before = UProject::default();
        let mut after = before.clone();
        after.name = "edited".into();
        let mut history = UndoManager::new(10);
        history.push_state(before.clone());
        history.undo(after);
        history.push_state(before.clone());
        history.push_state(before);
        assert!(!history.can_redo());
    }

    #[test]
    fn reducing_history_limit_evicts_old_snapshots_immediately() {
        let mut history = UndoManager::new(10);
        for idx in 0..4 {
            let mut state = UProject::default();
            state.name = format!("state {idx}");
            history.push_state(state);
        }
        history.set_max_history(2);
        assert_eq!(history.undo_stack.len(), 2);
    }
}

#[cfg(test)]
mod input_tests;
