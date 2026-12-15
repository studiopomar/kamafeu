use crate::project::model::UProject;
use std::collections::VecDeque;

#[derive(Debug, Clone)]
struct HistorySnapshot {
    project: UProject,
    revision: u64,
}

/// Fast change-detection predicate for `UProject` snapshots.
///
/// 1. Checks lightweight scalar metadata first (O(1)).
/// 2. Checks `Arc::ptr_eq` across all heavy `SharedVec` collections (O(1)) so
///    identical snapshots never traverse tracks, parts, notes, or curves.
/// 3. Falls back to element comparison only on collections that were forked
///    via `Arc::make_mut` (where unchanged inner `SharedVec`s still short-circuit
///    via `Arc::ptr_eq`).
pub(crate) fn projects_equivalent(a: &UProject, b: &UProject) -> bool {
    if !a.scalar_metadata_eq(b) {
        return false;
    }
    if a.shares_heavy_collections(b) {
        return true;
    }
    a.tracks == b.tracks
        && a.parts == b.parts
        && a.wave_parts == b.wave_parts
        && a.markers == b.markers
        && a.sections == b.sections
        && a.annotations == b.annotations
}

pub struct UndoManager {
    undo_stack: VecDeque<HistorySnapshot>,
    redo_stack: Vec<HistorySnapshot>,
    max_history: usize,
    generation: u64,
}

impl UndoManager {
    pub fn new(max_history: usize) -> Self {
        Self {
            undo_stack: VecDeque::with_capacity(max_history.clamp(1, 100)),
            redo_stack: Vec::new(),
            max_history: max_history.max(1),
            generation: 0,
        }
    }

    /// Monotonic counter incremented on every accepted history transition
    /// (push, undo, or redo).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns the revision ID of the most recent undo snapshot, if any.
    pub fn top_undo_revision(&self) -> Option<u64> {
        self.undo_stack.back().map(|entry| entry.revision)
    }

    pub fn push_state(&mut self, mut current: UProject) {
        self.redo_stack.clear();
        if let Some(last) = self.undo_stack.back() {
            if last.revision != 0
                && last.revision == current.revision()
                && last.project.shares_heavy_collections(&current)
                && last.project.scalar_metadata_eq(&current)
            {
                return;
            }
            if projects_equivalent(&last.project, &current) {
                return;
            }
        }
        if current.revision() == 0 {
            current.bump_revision();
        }
        if self.undo_stack.len() >= self.max_history {
            self.undo_stack.pop_front();
        }
        let revision = current.revision();
        self.undo_stack.push_back(HistorySnapshot {
            project: current,
            revision,
        });
        self.generation = self.generation.wrapping_add(1);
    }

    /// Applies the configured retention limit immediately and releases old
    /// project snapshots from memory.
    pub fn set_max_history(&mut self, max_history: usize) {
        self.max_history = max_history.max(1);
        while self.undo_stack.len() > self.max_history {
            self.undo_stack.pop_front();
        }
        self.undo_stack.shrink_to_fit();
        self.redo_stack.shrink_to_fit();
    }

    pub fn undo(&mut self, mut current: UProject) -> Option<UProject> {
        while let Some(prev) = self.undo_stack.pop_back() {
            if !projects_equivalent(&prev.project, &current) {
                if current.revision() == 0 {
                    current.bump_revision();
                }
                let revision = current.revision();
                self.redo_stack.push(HistorySnapshot {
                    project: current,
                    revision,
                });
                self.generation = self.generation.wrapping_add(1);
                return Some(prev.project);
            }
        }
        None
    }

    pub fn redo(&mut self, mut current: UProject) -> Option<UProject> {
        while let Some(next) = self.redo_stack.pop() {
            if !projects_equivalent(&next.project, &current) {
                if current.revision() == 0 {
                    current.bump_revision();
                }
                let revision = current.revision();
                self.undo_stack.push_back(HistorySnapshot {
                    project: current,
                    revision,
                });
                self.generation = self.generation.wrapping_add(1);
                return Some(next.project);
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
            if !projects_equivalent(&before, &self.project) {
                self.undo_manager.push_state(before);
                self.project.bump_revision();
            }
        }
        if let Some(snapshot) = self.piano_roll_state.property_project_snapshot.take() {
            self.piano_roll_state.property_edit_snapshot = None;
            if !projects_equivalent(&snapshot, &self.project) {
                self.undo_manager.push_state(*snapshot);
                self.project.bump_revision();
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
            if !projects_equivalent(&snapshot, &self.project) {
                self.undo_manager.push_state(snapshot);
                self.project.bump_revision();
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

    #[test]
    fn undo_snapshots_share_unchanged_arcs_and_track_generation_and_revisions() {
        use crate::project::model::{UTrack, UVoicePart};

        let mut base = UProject::default();
        base.tracks.push(UTrack {
            name: "Harmony".into(),
            ..UTrack::default()
        });
        base.parts.push(UVoicePart::new("Harmony Part", 1));
        base.parts[0].notes.push(UNote::new("a", "C4", 0.0, 480.0));
        base.parts[1].notes.push(UNote::new("e", "E4", 0.0, 480.0));

        let mut history = UndoManager::new(10);
        assert_eq!(history.generation(), 0);

        let rev0 = base.revision();
        history.push_state(base.clone());
        assert_eq!(history.generation(), 1);
        assert_eq!(history.top_undo_revision(), Some(rev0));

        // Pushing an identical snapshot hits the O(1) fast path and does not bump generation.
        history.push_state(base.clone());
        assert_eq!(history.generation(), 1);

        // Mutate only part 0's notes in the live project.
        let mut edited = base.clone();
        edited.parts[0]
            .notes
            .push(UNote::new("i", "G4", 480.0, 480.0));
        edited.bump_revision();

        // Snapshot inside UndoManager still shares `tracks` and `parts[1].notes` via Arc!
        let snapshot = &history.undo_stack.back().unwrap().project;
        assert!(snapshot.tracks.ptr_eq(&edited.tracks));
        assert!(snapshot.parts[1].notes.ptr_eq(&edited.parts[1].notes));
        assert!(!snapshot.parts[0].notes.ptr_eq(&edited.parts[0].notes));

        let undone = history.undo(edited.clone()).expect("undo");
        assert_eq!(history.generation(), 2);
        assert_eq!(undone.parts[0].notes.len(), 1);
        assert!(undone.tracks.ptr_eq(&edited.tracks));

        let redone = history.redo(undone).expect("redo");
        assert_eq!(history.generation(), 3);
        assert_eq!(redone.parts[0].notes.len(), 2);
    }
}

#[cfg(test)]
mod input_tests;
