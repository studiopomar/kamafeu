use crate::formats::ApsFormat;
use crate::formats::MidiFormat;
use crate::formats::SvpFormat;
use crate::formats::UfdataFormat;
use crate::formats::UstFormat;
use crate::formats::UstxFormat;
use crate::formats::VsqxFormat;
use crate::gui::history::UndoManager;
use crate::gui::{KamafeuStudioApp, PendingProjectAction};
use crate::oto::Voicebank;
use std::path::Path;
use std::path::PathBuf;

fn is_recovery_snapshot_path(path: &Path) -> bool {
    path.parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == ".kamafeu_snapshots")
        && path
            .file_stem()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.contains("_recovery_"))
}

#[cfg(not(target_arch = "wasm32"))]
fn save_recovery_snapshot(
    project: &crate::project::model::UProject,
    parent: &Path,
    stem: &str,
    timestamp: u64,
) -> Result<PathBuf, String> {
    let snapshot_dir = parent.join(".kamafeu_snapshots");
    std::fs::create_dir_all(&snapshot_dir).map_err(|error| error.to_string())?;
    let base_name = format!("{}_recovery_{}", stem, timestamp);
    let mut path = snapshot_dir.join(format!("{base_name}.aps"));
    let mut suffix = 2;
    while path.exists() {
        path = snapshot_dir.join(format!("{base_name}_{suffix}.aps"));
        suffix += 1;
    }
    ApsFormat::save_file(project, &path).map_err(|error| error.to_string())?;
    Ok(path)
}

fn track_uses_diffsinger(track: &crate::project::model::UTrack) -> bool {
    let has_diffsinger_settings = track.diffsinger_language.is_some()
        || track.diffsinger_speaker.is_some()
        || track.diffsinger_phonemizer.is_some()
        || track.diffsinger_provider.is_some();
    let Some(path) = track.voicebank_path.as_deref() else {
        return has_diffsinger_settings;
    };
    if crate::voicebank::diffsinger::DiffSingerBank::inspect(path).is_ok() {
        return true;
    }
    let path = Path::new(path);
    // A newly selected classic bank takes precedence over stale optional
    // DiffSinger settings left on a track from an earlier selection.
    if path.is_file() || path.join("oto.ini").is_file() {
        return false;
    }
    has_diffsinger_settings
}

fn sync_voicebank_metadata(
    project: &mut crate::project::model::UProject,
    active_track_index: usize,
    classic_bank: Option<(&str, &Path)>,
) {
    let active_diffsinger = project
        .tracks
        .get(active_track_index)
        .filter(|track| track_uses_diffsinger(track))
        .and_then(|track| {
            track
                .voicebank_path
                .clone()
                .map(|path| (track.singer.clone(), path))
        });

    if let Some((name, path)) = active_diffsinger {
        project.voicebank = Some(name);
        project.voicebank_path = Some(path);
    } else if let Some((name, path)) = classic_bank {
        project.voicebank = Some(name.to_owned());
        project.voicebank_path = Some(path.to_string_lossy().into_owned());
    }

    if let Some((name, path)) = classic_bank {
        for track in &mut project.tracks {
            if track_uses_diffsinger(track) {
                continue;
            }
            if track.singer.is_empty()
                || track.singer == "Default Singer"
                || track.singer == "Cantor Padrão"
            {
                track.singer = name.to_owned();
            }
            track.voicebank_path = Some(path.to_string_lossy().into_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_recovery_snapshot_path, save_recovery_snapshot, sync_voicebank_metadata};
    use crate::formats::ApsFormat;
    use std::path::Path;

    #[test]
    fn recognizes_only_snapshots_inside_the_recovery_directory() {
        assert!(is_recovery_snapshot_path(Path::new(
            "/tmp/.kamafeu_snapshots/song_recovery_123.aps"
        )));
        assert!(!is_recovery_snapshot_path(Path::new(
            "/tmp/song_recovery_123.aps"
        )));
        assert!(!is_recovery_snapshot_path(Path::new(
            "/tmp/.kamafeu_snapshots/song.aps"
        )));
    }

    #[test]
    fn saving_keeps_active_diffsinger_track_instead_of_classic_voicebank() {
        let mut project = crate::project::model::UProject::default();
        let track = &mut project.tracks[0];
        track.singer = "VIICTOR_v110".into();
        track.voicebank_path = Some("/voicebanks/VIICTOR/configs".into());
        track.diffsinger_language = Some("pt".into());
        track.diffsinger_speaker = Some("standard".into());
        sync_voicebank_metadata(
            &mut project,
            0,
            Some(("UTAU Singer", Path::new("/voicebanks/utau"))),
        );
        assert_eq!(project.voicebank.as_deref(), Some("VIICTOR_v110"));
        assert_eq!(
            project.voicebank_path.as_deref(),
            Some("/voicebanks/VIICTOR/configs")
        );
        assert_eq!(project.tracks[0].singer, "VIICTOR_v110");
        assert_eq!(
            project.tracks[0].voicebank_path.as_deref(),
            Some("/voicebanks/VIICTOR/configs")
        );
        let file = tempfile::NamedTempFile::new().unwrap();
        ApsFormat::save_file(&project, file.path()).unwrap();
        let reopened = ApsFormat::load_file(file.path()).unwrap();
        assert_eq!(reopened.voicebank.as_deref(), Some("VIICTOR_v110"));
        assert_eq!(reopened.tracks[0].singer, "VIICTOR_v110");
        assert_eq!(
            reopened.tracks[0].voicebank_path.as_deref(),
            Some("/voicebanks/VIICTOR/configs")
        );
        assert_eq!(
            reopened.tracks[0].diffsinger_language.as_deref(),
            Some("pt")
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn recovery_snapshots_roundtrip_and_avoid_timestamp_collisions() {
        let directory = tempfile::tempdir().unwrap();
        let mut project = crate::project::model::UProject::default();
        project.name = "Snapshot fixture".into();
        project.bpm = 142.0;

        let first = save_recovery_snapshot(&project, directory.path(), "song", 1234).unwrap();
        let second = save_recovery_snapshot(&project, directory.path(), "song", 1234).unwrap();

        assert_eq!(first.file_name().unwrap(), "song_recovery_1234.aps");
        assert_eq!(second.file_name().unwrap(), "song_recovery_1234_2.aps");
        assert!(is_recovery_snapshot_path(&first));
        assert_eq!(ApsFormat::load_file(&first).unwrap(), project);
        assert_eq!(ApsFormat::load_file(&second).unwrap(), project);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn autosave_timer_and_crash_recovery_full_cycle() {
        let directory = tempfile::tempdir().unwrap();
        let project_file = directory.path().join("disco_session.aps");
        let mut app = crate::gui::voicebank_actions::tests::test_app();
        app.current_project_path = Some(project_file.clone());
        app.project.name = "Disco Session".into();
        app.project.parts[0]
            .notes
            .push(crate::project::model::UNote::new("la", "C4", 0.0, 480.0));
        ApsFormat::save_file(&app.project, &project_file).unwrap();

        // Clean project or recent autosave should not write a snapshot
        app.config.workflow.auto_save_enabled = true;
        app.config.workflow.auto_save_interval_sec = 30;
        app.is_dirty = false;
        app.last_autosave_at = web_time::Instant::now() - std::time::Duration::from_secs(120);
        app.autosave_recovery_snapshot_if_due();
        assert!(app.recovery_snapshot_paths().unwrap().is_empty());

        // User edits project (becomes dirty), timer not yet elapsed -> no snapshot yet
        app.project.parts[0].notes[0].lyric = "lu".into();
        app.project
            .markers
            .push(crate::project::model::UProjectMarker::new("Chorus", 960.0));
        app.is_dirty = true;
        app.last_autosave_at = web_time::Instant::now();
        app.autosave_recovery_snapshot_if_due();
        assert!(app.recovery_snapshot_paths().unwrap().is_empty());

        // Timer elapses -> autosave writes snapshot to .kamafeu_snapshots/
        app.last_autosave_at = web_time::Instant::now() - std::time::Duration::from_secs(35);
        app.autosave_recovery_snapshot_if_due();
        let snapshots = app.recovery_snapshot_paths().unwrap();
        assert_eq!(snapshots.len(), 1);

        // Simulate unexpected termination and reopening the last saved file on disk
        let mut reopened_app = crate::gui::voicebank_actions::tests::test_app();
        reopened_app.open_project_from_path(&project_file);
        assert_eq!(reopened_app.project.parts[0].notes[0].lyric, "la");
        assert!(reopened_app.project.markers.is_empty());

        // Discover crash recovery snapshot and restore selectively & completely
        let discovered = reopened_app.recovery_snapshot_paths().unwrap();
        assert_eq!(discovered.len(), 1);
        let snapshot_proj = ApsFormat::load_file(&discovered[0]).unwrap();
        let diff = crate::project::ProjectDiff::between(&reopened_app.project, &snapshot_proj);
        assert_eq!(diff.changed_note_indices, vec![0]);
        assert!(diff.markers_differ);

        let restored = crate::project::restore_markers_and_sections(
            &crate::project::restore_note_indices(&reopened_app.project, &snapshot_proj, &[0])
                .unwrap(),
            &snapshot_proj,
        )
        .unwrap();
        assert_eq!(restored.parts[0].notes[0].lyric, "lu");
        assert_eq!(restored.markers.len(), 1);
        assert_eq!(restored.markers[0].name, "Chorus");
    }
}
#[cfg(target_arch = "wasm32")]
static WEB_FILE_QUEUE: std::sync::OnceLock<std::sync::Mutex<Vec<(String, Vec<u8>)>>> =
    std::sync::OnceLock::new();

#[cfg(target_arch = "wasm32")]
pub fn web_file_queue() -> &'static std::sync::Mutex<Vec<(String, Vec<u8>)>> {
    WEB_FILE_QUEUE.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

impl KamafeuStudioApp {
    pub fn set_imported_phoneme_policy(
        &mut self,
        policy: crate::project::model::ImportedPhonemePolicy,
    ) {
        self.imported_phoneme_policy = policy;
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn request_project_action(&mut self, action: PendingProjectAction) {
        if self.is_dirty && self.config.workflow.confirm_on_exit_dirty {
            self.pending_project_action = Some(action);
            self.exit_confirmation_open = true;
        } else {
            self.apply_project_action(action);
        }
    }

    pub(crate) fn apply_project_action(&mut self, action: PendingProjectAction) {
        match action {
            PendingProjectAction::New => self.new_project(),
            PendingProjectAction::Open(path) => self.open_project_from_path(&path),
        }
        self.pending_project_action = None;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn recovery_snapshot_paths(&self) -> Result<Vec<PathBuf>, String> {
        let parent = self
            .current_project_path
            .as_ref()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let snapshot_dir = parent.join(".kamafeu_snapshots");
        if !snapshot_dir.exists() {
            return Ok(Vec::new());
        }

        let mut snapshots = std::fs::read_dir(snapshot_dir)
            .map_err(|error| error.to_string())?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("aps"))
                    && is_recovery_snapshot_path(path)
            })
            .collect::<Vec<_>>();
        snapshots.sort_by(|left, right| {
            let left_time = std::fs::metadata(left)
                .and_then(|meta| meta.modified())
                .ok();
            let right_time = std::fs::metadata(right)
                .and_then(|meta| meta.modified())
                .ok();
            right_time.cmp(&left_time).then_with(|| right.cmp(left))
        });
        Ok(snapshots)
    }

    pub fn create_project_snapshot(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.last_autosave_at = web_time::Instant::now();
            if let Err(error) = self.write_recovery_snapshot(true) {
                self.transport_state.status_message =
                    format!("Não foi possível salvar o snapshot: {error}");
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.transport_state.status_message =
                "Snapshots locais não estão disponíveis na edição Web".to_string();
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn autosave_recovery_snapshot_if_due(&mut self) {
        if !self.config.workflow.auto_save_enabled || !self.is_dirty {
            return;
        }
        let interval = self.config.workflow.auto_save_interval_sec.clamp(30, 600);
        if self.last_autosave_at.elapsed().as_secs() < u64::from(interval) {
            return;
        }
        self.last_autosave_at = web_time::Instant::now();
        let _ = self.write_recovery_snapshot(false);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn write_recovery_snapshot(&mut self, notify: bool) -> Result<PathBuf, String> {
        let parent = self
            .current_project_path
            .as_ref()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let secs = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let stem = self
            .current_project_path
            .as_ref()
            .and_then(|path| path.file_stem().and_then(|value| value.to_str()))
            .filter(|value| !value.trim().is_empty())
            .unwrap_or("projeto");
        let path = save_recovery_snapshot(&self.project, &parent, stem, secs)?;
        let time_str = format!("timestamp {}", secs);
        self.last_snapshot_time = Some(time_str.clone());
        if notify {
            self.transport_state.status_message =
                format!("Snapshot recuperável salvo ({})", time_str);
        }
        Ok(path)
    }

    pub fn reveal_project_in_finder(&self) {
        if let Some(ref path) = self.current_project_path {
            #[cfg(target_os = "macos")]
            {
                let _ = std::process::Command::new("open")
                    .arg("-R")
                    .arg(path)
                    .spawn();
            }
            #[cfg(target_os = "windows")]
            {
                let _ = std::process::Command::new("explorer")
                    .arg(format!("/select,\"{}\"", path.display()))
                    .spawn();
            }
            #[cfg(target_os = "linux")]
            {
                if let Some(parent) = path.parent() {
                    let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
                }
            }
        } else {
            #[cfg(target_os = "macos")]
            let _ = std::process::Command::new("open").arg(".").spawn();
            #[cfg(target_os = "windows")]
            let _ = std::process::Command::new("explorer").arg(".").spawn();
            #[cfg(target_os = "linux")]
            let _ = std::process::Command::new("xdg-open").arg(".").spawn();
        }
    }

    pub fn load_project_template(&mut self, template_name: &str) {
        self.push_history();
        let mut p = crate::project::model::UProject::default();
        match template_name {
            "pop" => {
                p.name = "Novo Projeto Pop".to_string();
                p.bpm = 120.0;
                p.tracks = vec![
                    crate::project::model::UTrack {
                        name: "Vocal Principal (Lead)".to_string(),
                        singer: "Default Singer".to_string(),
                        volume_db: 0.0,
                        pan: 0.0,
                        ..Default::default()
                    },
                    crate::project::model::UTrack {
                        name: "Vocal Guia (Chords)".to_string(),
                        singer: "Default Singer".to_string(),
                        volume_db: -3.0,
                        pan: 0.0,
                        ..Default::default()
                    },
                ]
                .into();
                p.parts = vec![
                    crate::project::model::UVoicePart::new("Lead Part", 0),
                    crate::project::model::UVoicePart::new("Guide Part", 1),
                ]
                .into();
                self.piano_roll_state.active_scale =
                    crate::gui::piano_roll::state::MusicalScale::Major;
                self.piano_roll_state.scale_root_key = 0;
            }
            "ballad" => {
                p.name = "Nova Balada Acústica".to_string();
                p.bpm = 80.0;
                p.tracks = vec![
                    crate::project::model::UTrack {
                        name: "Vocal Principal".to_string(),
                        singer: "Default Singer".to_string(),
                        volume_db: 0.0,
                        pan: 0.0,
                        ..Default::default()
                    },
                    crate::project::model::UTrack {
                        name: "Harmonia Suave".to_string(),
                        singer: "Default Singer".to_string(),
                        volume_db: -4.0,
                        pan: -0.2,
                        ..Default::default()
                    },
                ]
                .into();
                p.parts = vec![
                    crate::project::model::UVoicePart::new("Lead Part", 0),
                    crate::project::model::UVoicePart::new("Harm Part", 1),
                ]
                .into();
                self.piano_roll_state.active_scale =
                    crate::gui::piano_roll::state::MusicalScale::NaturalMinor;
                self.piano_roll_state.scale_root_key = 9;
            }
            "rock" => {
                p.name = "Novo Projeto Rock".to_string();
                p.bpm = 160.0;
                p.tracks = vec![
                    crate::project::model::UTrack {
                        name: "Lead Vocal (Drive)".to_string(),
                        singer: "Default Singer".to_string(),
                        volume_db: 0.0,
                        pan: 0.0,
                        ..Default::default()
                    },
                    crate::project::model::UTrack {
                        name: "Backing Vocal L".to_string(),
                        singer: "Default Singer".to_string(),
                        volume_db: -3.5,
                        pan: -0.6,
                        ..Default::default()
                    },
                    crate::project::model::UTrack {
                        name: "Backing Vocal R".to_string(),
                        singer: "Default Singer".to_string(),
                        volume_db: -3.5,
                        pan: 0.6,
                        ..Default::default()
                    },
                ]
                .into();
                p.parts = vec![
                    crate::project::model::UVoicePart::new("Lead Part", 0),
                    crate::project::model::UVoicePart::new("Back L Part", 1),
                    crate::project::model::UVoicePart::new("Back R Part", 2),
                ]
                .into();
                self.piano_roll_state.active_scale =
                    crate::gui::piano_roll::state::MusicalScale::NaturalMinor;
                self.piano_roll_state.scale_root_key = 4;
            }
            "choir" => {
                p.name = "Novo Arranjo Coral".to_string();
                p.bpm = 100.0;
                p.tracks = vec![
                    crate::project::model::UTrack {
                        name: "Soprano".to_string(),
                        volume_db: 0.0,
                        pan: -0.4,
                        ..Default::default()
                    },
                    crate::project::model::UTrack {
                        name: "Alto".to_string(),
                        volume_db: 0.0,
                        pan: -0.15,
                        ..Default::default()
                    },
                    crate::project::model::UTrack {
                        name: "Tenor".to_string(),
                        volume_db: 0.0,
                        pan: 0.15,
                        ..Default::default()
                    },
                    crate::project::model::UTrack {
                        name: "Baixo".to_string(),
                        volume_db: 0.0,
                        pan: 0.4,
                        ..Default::default()
                    },
                ]
                .into();
                p.parts = vec![
                    crate::project::model::UVoicePart::new("Soprano Part", 0),
                    crate::project::model::UVoicePart::new("Alto Part", 1),
                    crate::project::model::UVoicePart::new("Tenor Part", 2),
                    crate::project::model::UVoicePart::new("Bass Part", 3),
                ]
                .into();
            }
            _ => {
                p.name = "Novo Projeto".to_string();
                p.bpm = 120.0;
                p.tracks = vec![crate::project::model::UTrack::default()].into();
                p.parts = vec![crate::project::model::UVoicePart::new("Part 1", 0)].into();
            }
        }
        self.project = p;
        self.transport_state.bpm = self.project.bpm;
        self.current_project_path = None;
        self.piano_roll_state.selected_note_index = None;
        self.piano_roll_state.selected_note_indices.clear();
        self.is_dirty = false;
        self.transport_state.status_message =
            format!("Modelo '{}' carregado com sucesso", template_name);
    }

    pub fn new_project(&mut self) {
        if self.is_dirty
            && self.config.workflow.confirm_on_exit_dirty
            && self.pending_project_action.is_none()
        {
            self.pending_project_action = Some(PendingProjectAction::New);
            self.exit_confirmation_open = true;
            return;
        }
        self.audio_player.stop();
        self.project = crate::project::model::UProject::default();
        self.current_project_path = None;
        self.transport_state.bpm = self.project.bpm;
        self.piano_roll_state.playhead_ms = 0.0;
        self.piano_roll_state.selected_note_index = None;
        self.piano_roll_state.selected_note_indices.clear();
        self.piano_roll_state.initial_scrolled = false;
        self.undo_manager = UndoManager::default();
        self.is_dirty = false;
        self.transport_state.status_message = "Novo projeto criado".to_string();
    }

    /// Resolve the bank carried by an imported project without discarding the
    /// bank already active in the editor.  Imported formats often contain only
    /// a singer name (or an absolute path from another machine), so the active
    /// bank is the deterministic final fallback.
    fn resolve_imported_voicebank(&mut self, format: &str, source: &str) {
        if self.project.phonemizer.is_none() {
            self.project.phonemizer = Some(self.vocal_mode_params.phonemizer_mode);
            crate::terminal_log::debug(
                "Import",
                format!(
                    "phonemizer fallback: format={format} source={source} using_active={:?}",
                    self.vocal_mode_params.phonemizer_mode
                ),
            );
        }
        for track in &mut self.project.tracks {
            if track.phonemizer.is_none() {
                track.phonemizer = self.project.phonemizer;
            }
        }
        let requested = self
            .project
            .voicebank_path
            .clone()
            .or_else(|| self.project.voicebank.clone())
            .or_else(|| {
                self.project
                    .tracks
                    .first()
                    .and_then(|track| track.voicebank_path.clone())
            })
            .or_else(|| {
                self.project
                    .tracks
                    .first()
                    .map(|track| track.singer.clone())
            });

        if let Some(target) = requested.as_deref() {
            if let Some(found_path) = crate::oto::SingerScanner::find_singer_by_name_or_path(
                target,
                &self.config.recent_voicebanks,
                &self.config.singers_paths,
            ) {
                let is_diffsinger = found_path.join("character.yaml").is_file()
                    && (found_path.join("dsconfig.yaml").is_file()
                        || found_path.join("configs/dsconfig.yaml").is_file());
                if is_diffsinger {
                    crate::terminal_log::info(
                        "Import",
                        format!("DiffSinger voicebank resolved: format={format} source={source} requested={target:?} path={found_path:?}"),
                    );
                    self.activate_singer_path(&found_path);
                    self.persist_imported_voicebank_context();
                    return;
                } else if let Ok(vb) = Voicebank::new(&found_path) {
                    crate::terminal_log::info(
                        "Import",
                        format!("voicebank resolved: format={format} source={source} requested={target:?} path={:?}", vb.root_path),
                    );
                    self.activate_voicebank(vb);
                    self.persist_imported_voicebank_context();
                    return;
                }
            }
        }

        crate::terminal_log::warn(
            "Import",
            format!("voicebank fallback: format={format} source={source} requested={requested:?} using_active={:?}", self.voicebank.as_ref().map(|vb| &vb.root_path)),
        );
        self.persist_imported_voicebank_context();
    }

    fn persist_imported_voicebank_context(&mut self) {
        let Some(vb) = self.voicebank.as_ref() else {
            return;
        };
        if self.project.voicebank_path.is_none() {
            self.project.voicebank_path = Some(vb.root_path.to_string_lossy().to_string());
        }
        if self.project.voicebank.is_none() {
            self.project.voicebank = Some(vb.name.clone());
        }
        let path = vb.root_path.to_string_lossy().to_string();
        for track in &mut self.project.tracks {
            if track.voicebank_path.is_none() {
                track.voicebank_path = Some(path.clone());
            }
            if track.singer.trim().is_empty() {
                track.singer = vb.name.clone();
            }
        }
    }

    pub fn open_project_from_path(&mut self, path: &Path) {
        if self.is_dirty
            && self.config.workflow.confirm_on_exit_dirty
            && self.pending_project_action.is_none()
        {
            self.pending_project_action = Some(PendingProjectAction::Open(path.to_path_buf()));
            self.exit_confirmation_open = true;
            return;
        }
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        if matches!(extension.as_str(), "wav" | "mp3" | "ogg" | "flac") {
            self.import_audio_track_from_path(path);
            return;
        }

        let is_recovery_snapshot = is_recovery_snapshot_path(path);
        let loaded = match extension.as_str() {
            "aps" => ApsFormat::load_file(path)
                .or_else(|_| UstxFormat::load_file(path))
                .or_else(|_| UfdataFormat::load_file(path)),
            "mid" | "midi" => MidiFormat::load_file(path).or_else(|_| VsqxFormat::load_file(path)),
            "ust" => UstFormat::load_file(path).or_else(|_| UstxFormat::load_file(path)),
            "ustx" => UstxFormat::load_file(path)
                .or_else(|_| ApsFormat::load_file(path))
                .or_else(|_| UstFormat::load_file(path)),
            "ufdata" => UfdataFormat::load_file(path)
                .or_else(|_| SvpFormat::load_file(path))
                .or_else(|_| ApsFormat::load_file(path)),
            "svp" => SvpFormat::load_file(path)
                .or_else(|_| UfdataFormat::load_file(path))
                .or_else(|_| ApsFormat::load_file(path)),
            "vsqx" | "vsq" => VsqxFormat::load_file(path)
                .or_else(|_| MidiFormat::load_file(path))
                .or_else(|_| UfdataFormat::load_file(path)),
            "json" => UfdataFormat::load_file(path)
                .or_else(|_| SvpFormat::load_file(path))
                .or_else(|_| ApsFormat::load_file(path))
                .or_else(|_| UstxFormat::load_file(path)),
            _ => ApsFormat::load_file(path)
                .or_else(|_| SvpFormat::load_file(path))
                .or_else(|_| UstxFormat::load_file(path))
                .or_else(|_| UfdataFormat::load_file(path))
                .or_else(|_| UstFormat::load_file(path))
                .or_else(|_| VsqxFormat::load_file(path))
                .or_else(|_| MidiFormat::load_file(path)),
        };
        match loaded {
            Ok(mut proj) => {
                proj.imported_phoneme_policy = self.imported_phoneme_policy;
                proj.normalize();
                if proj.imported_phoneme_policy
                    == crate::project::model::ImportedPhonemePolicy::Recalculate
                {
                    crate::terminal_log::debug(
                        "Import",
                        format!(
                            "phonemes: format={extension} source={} policy=recalculate",
                            path.display()
                        ),
                    );
                    proj.recalculate_imported_phonemes();
                } else {
                    crate::terminal_log::debug(
                        "Import",
                        format!(
                            "phonemes: format={extension} source={} policy=preserve",
                            path.display()
                        ),
                    );
                }
                self.audio_player.stop();
                self.project = proj;
                self.transport_state.bpm = self.project.bpm;
                self.piano_roll_state.selected_note_index = None;
                self.piano_roll_state.selected_note_indices.clear();
                self.undo_manager = UndoManager::default();
                self.is_dirty = false;

                if extension == "aps" && !is_recovery_snapshot {
                    self.current_project_path = Some(path.to_path_buf());
                } else {
                    self.current_project_path = None;
                }

                if let Some(mode) = self
                    .project
                    .phonemizer
                    .or_else(|| self.project.tracks.first().and_then(|t| t.phonemizer))
                {
                    self.vocal_mode_params.phonemizer_mode = mode;
                }

                self.resolve_imported_voicebank(&extension, &path.to_string_lossy());

                if let Some(ref resampler) = self.project.resampler.clone().or_else(|| {
                    self.project
                        .tracks
                        .first()
                        .and_then(|t| t.resampler.clone())
                }) {
                    self.selected_resampler =
                        crate::drivers::canonical_resampler_display_label(resampler);
                }

                if let Some(ref wavtool) = self
                    .project
                    .wavtool
                    .clone()
                    .or_else(|| self.project.tracks.first().and_then(|t| t.wavtool.clone()))
                {
                    self.selected_wavtool = wavtool.clone();
                }

                self.restore_render_profile_for_active_context();

                if let Some(sr) = self.project.sample_rate {
                    self.sample_rate = sr;
                }
                if let Some(threads) = self.project.render_threads {
                    self.render_threads = threads;
                }

                let first_pos = self
                    .project
                    .parts
                    .iter()
                    .flat_map(|p| p.notes.iter())
                    .map(|n| n.position_ms)
                    .fold(f64::INFINITY, f64::min);

                if first_pos.is_finite() && first_pos > 0.0 {
                    self.piano_roll_state.playhead_ms = first_pos;
                } else {
                    self.piano_roll_state.playhead_ms = 0.0;
                }

                self.piano_roll_state.initial_scrolled = false;
                if !is_recovery_snapshot {
                    self.config.add_recent_project(path.to_path_buf());
                }
                self.transport_state.status_message = if is_recovery_snapshot {
                    "Snapshot recuperado. Use Salvar Como para criar seu projeto.".to_string()
                } else {
                    format!("Projeto aberto: {:?}", path.file_name().unwrap_or_default())
                };
            }
            Err(e) => {
                self.transport_state.status_message = format!("Erro ao abrir projeto: {}", e);
            }
        }
    }

    pub fn open_project_from_bytes(&mut self, file_name: &str, bytes: &[u8]) {
        let extension = std::path::Path::new(file_name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        if matches!(extension.as_str(), "wav" | "mp3" | "ogg" | "flac") {
            self.transport_state.status_message =
                format!("Arquivo de áudio carregado: {}", file_name);
            return;
        }

        let content_str = String::from_utf8_lossy(bytes);
        let loaded = match extension.as_str() {
            "aps" => ApsFormat::parse_str(&content_str)
                .or_else(|_| UstxFormat::parse_str(&content_str))
                .or_else(|_| UfdataFormat::parse_str(&content_str)),
            "mid" | "midi" => {
                MidiFormat::parse_bytes(bytes).or_else(|_| VsqxFormat::parse_str(&content_str))
            }
            "ust" => UstFormat::parse_bytes(bytes)
                .or_else(|_| UstFormat::parse_str(&content_str))
                .or_else(|_| UstxFormat::parse_str(&content_str)),
            "ustx" => UstxFormat::parse_str(&content_str)
                .or_else(|_| ApsFormat::parse_str(&content_str))
                .or_else(|_| UstFormat::parse_bytes(bytes)),
            "ufdata" => UfdataFormat::parse_str(&content_str)
                .or_else(|_| SvpFormat::parse_bytes(bytes))
                .or_else(|_| ApsFormat::parse_str(&content_str)),
            "svp" => SvpFormat::parse_bytes(bytes)
                .or_else(|_| SvpFormat::parse_str(&content_str))
                .or_else(|_| UfdataFormat::parse_str(&content_str)),
            "vsqx" | "vsq" => {
                VsqxFormat::parse_str(&content_str).or_else(|_| MidiFormat::parse_bytes(bytes))
            }
            "json" => UfdataFormat::parse_str(&content_str)
                .or_else(|_| SvpFormat::parse_str(&content_str))
                .or_else(|_| ApsFormat::parse_str(&content_str)),
            _ => ApsFormat::parse_str(&content_str)
                .or_else(|_| SvpFormat::parse_bytes(bytes))
                .or_else(|_| UstxFormat::parse_str(&content_str))
                .or_else(|_| UfdataFormat::parse_str(&content_str))
                .or_else(|_| UstFormat::parse_bytes(bytes))
                .or_else(|_| MidiFormat::parse_bytes(bytes))
                .or_else(|_| VsqxFormat::parse_str(&content_str)),
        };

        match loaded {
            Ok(mut proj) => {
                proj.imported_phoneme_policy = self.imported_phoneme_policy;
                proj.normalize();
                if proj.imported_phoneme_policy
                    == crate::project::model::ImportedPhonemePolicy::Recalculate
                {
                    crate::terminal_log::debug(
                        "Import",
                        format!(
                            "phonemes: format={extension} source={file_name} policy=recalculate"
                        ),
                    );
                    proj.recalculate_imported_phonemes();
                } else {
                    crate::terminal_log::debug(
                        "Import",
                        format!("phonemes: format={extension} source={file_name} policy=preserve"),
                    );
                }
                self.audio_player.stop();
                self.project = proj;
                self.transport_state.bpm = self.project.bpm;
                self.piano_roll_state.selected_note_index = None;
                self.piano_roll_state.selected_note_indices.clear();
                self.undo_manager = UndoManager::default();
                self.is_dirty = false;
                self.current_project_path = Some(PathBuf::from(file_name));
                self.resolve_imported_voicebank(&extension, file_name);

                if let Some(mode) = self
                    .project
                    .phonemizer
                    .or_else(|| self.project.tracks.first().and_then(|t| t.phonemizer))
                {
                    self.vocal_mode_params.phonemizer_mode = mode;
                }

                if let Some(ref resampler) = self.project.resampler.clone().or_else(|| {
                    self.project
                        .tracks
                        .first()
                        .and_then(|t| t.resampler.clone())
                }) {
                    self.selected_resampler =
                        crate::drivers::canonical_resampler_display_label(resampler);
                }

                if let Some(ref wavtool) = self
                    .project
                    .wavtool
                    .clone()
                    .or_else(|| self.project.tracks.first().and_then(|t| t.wavtool.clone()))
                {
                    self.selected_wavtool = wavtool.clone();
                }

                self.restore_render_profile_for_active_context();

                if let Some(sr) = self.project.sample_rate {
                    self.sample_rate = sr;
                }
                if let Some(threads) = self.project.render_threads {
                    self.render_threads = threads;
                }

                let first_pos = self
                    .project
                    .parts
                    .iter()
                    .flat_map(|p| p.notes.iter())
                    .map(|n| n.position_ms)
                    .fold(f64::INFINITY, f64::min);

                if first_pos.is_finite() && first_pos > 0.0 {
                    self.piano_roll_state.playhead_ms = first_pos;
                } else {
                    self.piano_roll_state.playhead_ms = 0.0;
                }

                self.piano_roll_state.initial_scrolled = false;
                self.transport_state.status_message = format!("Projeto aberto: {}", file_name);
            }
            Err(e) => {
                self.transport_state.status_message = format!("Erro ao abrir arquivo: {}", e);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_project_dialog(&mut self) {
        if let Some(path) = crate::dialogs::FileDialog::new()
            .set_title("Abrir Projeto / Importar Formato")
            .add_filter(
                "Todos os Formatos Suportados (*.aps, *.ustx, *.ust, *.ufdata, *.svp, *.vsqx, *.vsq, *.mid, *.json)",
                &[
                    "aps", "APS",
                    "ustx", "USTX",
                    "ust", "UST",
                    "ufdata", "UFDATA",
                    "svp", "SVP",
                    "vsqx", "VSQX",
                    "vsq", "VSQ",
                    "mid", "MID",
                    "midi", "MIDI",
                    "json", "JSON",
                ],
            )
            .add_filter("Arquivo Projeto Saturno (*.aps)", &["aps", "APS"])
            .add_filter("UtaFormatix Data (*.ufdata, *.json)", &["ufdata", "UFDATA", "json", "JSON"])
            .add_filter("Projeto OpenUTAU (*.ustx)", &["ustx", "USTX"])
            .add_filter("Sequência UTAU (*.ust)", &["ust", "UST"])
            .add_filter("Projeto Synthesizer V (*.svp)", &["svp", "SVP"])
            .add_filter("Sequência Vocaloid (*.vsqx, *.vsq)", &["vsqx", "VSQX", "vsq", "VSQ"])
            .add_filter("Arquivo MIDI Padrão (*.mid, *.midi)", &["mid", "MID", "midi", "MIDI"])
            .pick_file()
        {
            self.open_project_from_path(&path);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn open_project_dialog(&mut self) {
        use wasm_bindgen::prelude::*;
        use wasm_bindgen::JsCast;
        use web_sys::{FileReader, HtmlInputElement};

        let document = match web_sys::window().and_then(|w| w.document()) {
            Some(d) => d,
            None => return,
        };
        let input: HtmlInputElement = match document.create_element("input") {
            Ok(el) => match el.dyn_into() {
                Ok(input) => input,
                Err(_) => return,
            },
            Err(_) => return,
        };
        input.set_type("file");
        input.set_accept(
            ".aps,.ustx,.ust,.ufdata,.svp,.vsqx,.vsq,.mid,.midi,.json,.wav,.mp3,.ogg,.flac",
        );

        let closure = Closure::wrap(Box::new(move |event: web_sys::Event| {
            let target = event
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok());
            if let Some(target) = target {
                if let Some(files) = target.files() {
                    if let Some(file) = files.get(0) {
                        let file_name = file.name();
                        if let Ok(reader) = FileReader::new() {
                            let reader_clone = reader.clone();
                            let fname = file_name.clone();
                            let onload = Closure::wrap(Box::new(move |_: web_sys::Event| {
                                if let Ok(result) = reader_clone.result() {
                                    let uint8_array = js_sys::Uint8Array::new(&result);
                                    let bytes = uint8_array.to_vec();
                                    if let Ok(mut q) = web_file_queue().lock() {
                                        q.push((fname.clone(), bytes));
                                    }
                                }
                            })
                                as Box<dyn FnMut(_)>);
                            reader.set_onload(Some(onload.as_ref().unchecked_ref()));
                            onload.forget();
                            let _ = reader.read_as_array_buffer(&file);
                        }
                    }
                }
            }
        }) as Box<dyn FnMut(_)>);

        input.set_onchange(Some(closure.as_ref().unchecked_ref()));
        closure.forget();
        input.click();
    }

    pub(super) fn sync_project_meta_before_save(&mut self) {
        self.project.bpm = self.transport_state.bpm;
        if self.project.name.trim().is_empty() || self.project.name == "Novo Projeto" {
            if let Some(ref path) = self.current_project_path {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    self.project.name = stem.to_string();
                }
            }
        }
        self.project.phonemizer = Some(self.vocal_mode_params.phonemizer_mode);
        self.project.resampler = Some(self.selected_resampler.clone());
        self.project.wavtool = Some(self.selected_wavtool.clone());
        self.project.sample_rate = Some(self.sample_rate);
        self.project.render_threads = Some(self.render_threads);
        // Render progress is diagnostic/session state, but it is part of APS
        // so an interrupted preview remains inspectable after reopening.
        if self.project.render_state.is_none() && self.failed_chunk.is_some() {
            self.project.render_state = Some(Default::default());
        }

        let classic_bank = self
            .voicebank
            .as_ref()
            .map(|vb| (vb.name.as_str(), vb.root_path.as_path()));
        sync_voicebank_metadata(&mut self.project, self.active_track_index, classic_bank);

        for track in &mut self.project.tracks {
            track.phonemizer = Some(self.vocal_mode_params.phonemizer_mode);
            track.resampler = Some(self.selected_resampler.clone());
            track.wavtool = Some(self.selected_wavtool.clone());
        }
    }

    pub fn compute_next_incremental_path(current: &std::path::Path) -> std::path::PathBuf {
        let parent = current
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        let ext = current
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("aps");
        let stem = current
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("projeto");

        let (base_stem, start_num) = if let Some(idx) = stem.rfind("_v") {
            let suffix = &stem[idx + 2..];
            if let Ok(num) = suffix.parse::<u32>() {
                (&stem[..idx], num + 1)
            } else {
                (stem, 2)
            }
        } else {
            (stem, 2)
        };

        let mut candidate_num = start_num;
        loop {
            let candidate_name = format!("{}_v{}.{}", base_stem, candidate_num, ext);
            let candidate_path = parent.join(&candidate_name);
            if !candidate_path.exists() {
                return candidate_path;
            }
            candidate_num += 1;
        }
    }

    pub fn save_project_incremental_version(&mut self) {
        self.sync_project_meta_before_save();
        let next_path = if let Some(ref current) = self.current_project_path {
            Self::compute_next_incremental_path(current)
        } else {
            let stem = self.project.name.trim();
            let base = if stem.is_empty() || stem == "Novo Projeto" {
                "projeto".to_string()
            } else {
                stem.to_string()
            };
            std::path::PathBuf::from(format!("{}_v1.aps", base))
        };

        if let Err(e) = ApsFormat::save_file(&self.project, &next_path) {
            self.transport_state.status_message =
                format!("Erro ao salvar versão incremental: {}", e);
        } else {
            self.current_project_path = Some(next_path.clone());
            if let Some(stem) = next_path.file_stem().and_then(|s| s.to_str()) {
                self.project.name = stem.to_string();
            }
            self.is_dirty = false;
            self.config.add_recent_project(next_path.clone());
            self.persist_config();
            let name_str = next_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("arquivo.aps");
            self.transport_state.status_message =
                format!("Nova versão incremental salva: {}", name_str);
        }
    }

    pub fn save_project_backup_copy(&mut self) {
        self.sync_project_meta_before_save();
        let parent = self
            .current_project_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let stem = self
            .current_project_path
            .as_ref()
            .and_then(|p| p.file_stem().and_then(|s| s.to_str()))
            .unwrap_or_else(|| self.project.name.trim());
        let stem_clean = if stem.is_empty() || stem == "Novo Projeto" {
            "projeto"
        } else {
            stem
        };

        let backup_dir = parent.join(".kamafeu_backups");
        let _ = std::fs::create_dir_all(&backup_dir);

        let secs = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let backup_filename = format!("{}_backup_{}.aps", stem_clean, secs);
        let backup_path = backup_dir.join(&backup_filename);

        if let Err(e) = ApsFormat::save_file(&self.project, &backup_path) {
            self.transport_state.status_message = format!("Erro ao salvar cópia de backup: {}", e);
        } else {
            self.transport_state.status_message = format!(
                "Cópia de backup salva em: .kamafeu_backups/{}",
                backup_filename
            );
        }
    }

    pub fn save_project(&mut self) {
        self.sync_project_meta_before_save();
        if let Some(ref path) = self.current_project_path.clone() {
            if path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase()
                == "aps"
            {
                if let Err(e) = ApsFormat::save_file(&self.project, path) {
                    self.transport_state.status_message = format!("Erro ao salvar projeto: {}", e);
                } else {
                    self.is_dirty = false;
                    self.config.add_recent_project(path.clone());
                    self.transport_state.status_message =
                        format!("Projeto salvo: {:?}", path.file_name().unwrap_or_default());
                }
                return;
            }
        }
        self.save_project_as_dialog();
    }

    pub fn save_project_as_dialog(&mut self) {
        self.sync_project_meta_before_save();
        let default_name = if let Some(ref p) = self.current_project_path {
            p.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("project.aps")
                .to_string()
        } else {
            let stem = self.project.name.trim();
            if stem.is_empty() || stem == "Novo Projeto" {
                "project.aps".to_string()
            } else {
                format!("{}.aps", stem)
            }
        };

        if let Some(path) = crate::dialogs::FileDialog::new()
            .set_title("Salvar Projeto Como")
            .set_file_name(&default_name)
            .add_filter("Arquivo Projeto Saturno (*.aps)", &["aps"])
            .add_filter("UtaFormatix Data (*.ufdata)", &["ufdata"])
            .add_filter("Projeto OpenUTAU (*.ustx)", &["ustx"])
            .add_filter("Sequência UTAU (*.ust)", &["ust"])
            .add_filter("Projeto Synthesizer V (*.svp)", &["svp"])
            .add_filter("Sequência Vocaloid (*.vsqx)", &["vsqx"])
            .add_filter("Arquivo MIDI Padrão (*.mid)", &["mid", "midi"])
            .save_file()
        {
            let extension = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            let saved = match extension.as_str() {
                "aps" => ApsFormat::save_file(&self.project, &path),
                "ufdata" | "json" => UfdataFormat::save_file(&self.project, &path),
                "mid" | "midi" => MidiFormat::save_file(&self.project, &path),
                "ust" => UstFormat::save_file(&self.project, &path),
                "ustx" => UstxFormat::save_file(&self.project, &path),
                "svp" => SvpFormat::save_file(&self.project, &path),
                "vsqx" | "vsq" => VsqxFormat::save_file(&self.project, &path),
                _ => ApsFormat::save_file(&self.project, &path),
            };
            match saved {
                Ok(()) => {
                    self.is_dirty = false;
                    if extension == "aps" {
                        self.current_project_path = Some(path.clone());
                    }
                    self.config.add_recent_project(path.clone());
                    self.transport_state.status_message = format!(
                        "Projeto salvo com sucesso: {:?}",
                        path.file_name().unwrap_or_default()
                    );
                }
                Err(e) => {
                    self.transport_state.status_message = format!("Erro ao salvar projeto: {}", e);
                }
            }
        }
    }
}
