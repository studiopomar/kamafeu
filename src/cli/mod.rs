pub(crate) mod automation;
pub(crate) mod render_cmd;
pub(crate) mod reports;

use clap::{Parser, Subcommand};
use serde_json::{json, Value};
use std::fs;
use std::io::{Error, ErrorKind};
use std::path::PathBuf;

use kamafeu::{
    extensions::{
        built_in_capabilities, default_project_format_registry, discover,
        platform_capability_matrix, DiscoveredExtension,
    },
    oto::Voicebank,
    project::model::UProject,
    renderer::{AudioExportFormat, RenderProvenance},
};

use automation::{run_automation, run_mcp};
use render_cmd::{render_project_to_file, render_summary_json};
use reports::{
    cache_info_json, convert_project, extension_entrypoint_status, parse_extension_parameters,
    permission_policy, project_validation_json, voicebank_catalog_json, wasm_verification_json,
};

#[derive(Parser)]
#[command(name = "kamafeu", version)]
#[command(about = "OpenUTAU-style voice synthesizer core and Piano Roll GUI in Rust", long_about = None)]
pub(crate) struct Cli {
    /// Emit machine-readable JSON for inspection and validation commands
    #[arg(long, global = true)]
    pub(crate) json: bool,

    #[command(subcommand)]
    pub(crate) command: Option<Commands>,
}

#[derive(Subcommand)]
pub(crate) enum Commands {
    /// Launch the OpenUTAU-style Piano Roll GUI Studio
    Gui,

    /// Inspect information about an UTAU voicebank directory
    VoicebankInfo {
        /// Path to the UTAU voicebank root folder
        path: PathBuf,

        /// Resolve one alias through prefix/suffix mapping and report its oto.ini entry
        #[arg(long)]
        alias: Option<String>,

        /// Pitch used when resolving `--alias`
        #[arg(long, default_value = "C4")]
        pitch: String,
    },

    /// List UTAU and OpenUTAU voicebanks found in singer folders
    Voicebanks {
        /// Singer folder to scan. May be specified more than once.
        #[arg(short = 'p', long = "path")]
        paths: Vec<PathBuf>,

        /// Also scan the standard OpenUTAU singer folders for this system
        #[arg(long)]
        include_default: bool,
    },

    /// Validate WAV files and oto.ini timing in an UTAU voicebank
    ValidateVoicebank {
        /// Path to the UTAU voicebank root folder
        path: PathBuf,
    },

    /// Convert an oto.ini voicebank into a separate, reviewable KFV 2 draft
    MigrateVoicebank {
        /// Path to the classic voicebank root folder
        path: PathBuf,

        /// Destination directory for the new KFV 2 bank; it must not exist
        destination: PathBuf,

        /// KFV 2 phonetic profile JSON
        #[arg(long)]
        profile: PathBuf,

        /// Optional JSON object mapping exact oto.ini aliases to phone arrays
        #[arg(long)]
        mapping: Option<PathBuf>,

        /// MIDI note number assigned to the single imported pitch layer
        #[arg(long, default_value_t = 60)]
        midi: u8,
    },

    /// Print project metadata, tracks and note counts without opening the GUI
    ProjectInfo {
        /// Project or score file (.aps, .ustx, .ust, .mid, .midi, .vsqx, .svp, .ufdata, .json)
        path: PathBuf,
    },

    /// Compare two project revisions without modifying either input
    Diff {
        /// Earlier project revision
        before: PathBuf,
        /// Later project revision
        after: PathBuf,
    },

    /// Inspect a render provenance sidecar without opening the project
    ProvenanceInfo {
        /// Path to a *.kamafeu.json sidecar
        path: PathBuf,
    },

    /// Validate project structure before rendering or committing an import
    ValidateProject {
        /// Project or score file to validate
        path: PathBuf,

        /// Also return a failure status for warnings, useful in CI before rendering
        #[arg(long)]
        fail_on_warning: bool,

        /// Optional extension catalog used to validate plugins persisted in APS
        #[arg(long)]
        extensions_path: Option<PathBuf>,
    },

    /// Convert a project between supported score formats without opening the GUI
    Convert {
        /// Source project or score file
        input: PathBuf,

        /// Destination file (.aps, .ustx, .ust, .mid, .midi, .vsqx, .svp, .ufdata, .json)
        output: PathBuf,

        /// Return a failure status when the post-conversion audit detects changed musical data
        #[arg(long)]
        fail_on_loss: bool,
    },

    /// List and validate extension manifests without executing their code
    Extensions {
        /// Folder containing extension directories
        #[arg(default_value = "extensions")]
        path: PathBuf,

        /// Start each declared WASM module inside the isolated compatibility runtime
        #[arg(long)]
        verify_wasm: bool,

        /// Explicitly grant a manifest permission for this verification run.
        #[arg(long = "grant-permission")]
        grant_permissions: Vec<String>,

        /// Show only extensions declaring this format
        #[arg(long)]
        format_filter: Option<String>,

        /// Show only extensions declaring this phonemizer
        #[arg(long)]
        phonemizer_filter: Option<String>,

        /// Explicitly execute one discovered WASM extension by manifest ID
        #[arg(long)]
        invoke_id: Option<String>,

        /// Export name used with --invoke-id
        #[arg(long, default_value = "analyze")]
        invoke_export: String,

        /// Integer argument passed to the selected export
        #[arg(long, default_value_t = 0)]
        invoke_argument: i32,

        /// Read the selected export as the bounded pointer/length bytes ABI
        #[arg(long)]
        invoke_bytes: bool,

        /// JSON parameter passed to the plugin (repeatable: key=value)
        #[arg(long = "invoke-parameter")]
        invoke_parameters: Vec<String>,
    },

    /// Report the checked-in feature matrix for desktop, Android and WASM
    PlatformInfo,

    /// Show render-cache location, size and hit statistics
    CacheInfo,

    /// Remove persistent render-cache entries older than the chosen age
    CachePrune {
        /// Age threshold in days
        #[arg(long, default_value_t = 30)]
        days: u32,
    },

    /// Run a local JSON Lines automation protocol on standard input/output
    Automation,

    /// Run a local Model Context Protocol server on standard input/output
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    Mcp {
        /// Optional workspace root directory confining all MCP file reads and writes
        #[arg(long)]
        workspace_root: Option<PathBuf>,
    },

    /// Generate a test UTAU voicebank with sample WAVs and oto.ini for quick testing
    GenSample {
        /// Destination directory to create the sample voicebank
        path: PathBuf,
    },

    /// Render an APS, UST, USTX, MIDI, VSQX, SVP, UFData, or JSON project to audio
    Render {
        /// Path to UTAU voicebank directory
        #[arg(short, long)]
        voicebank: PathBuf,

        /// Path to project or score file (.aps, .ustx, .ust, .mid, .midi, .vsqx, .svp, .ufdata, .json)
        #[arg(short, long)]
        input: PathBuf,

        /// Path to output audio file (.wav, .flac, .raw)
        #[arg(short, long, default_value = "output.wav")]
        output: PathBuf,

        /// Output encoding. `auto` selects from the output extension.
        #[arg(long, value_enum, default_value_t = RenderOutputFormat::Auto)]
        format: RenderOutputFormat,

        /// Apply deterministic TPDF dither when writing integer PCM
        #[arg(long)]
        dither: bool,

        /// Sample rate (Hz)
        #[arg(short, long, default_value_t = 44100)]
        sample_rate: u32,

        /// Use the native WORLD resampler instead of the classic engine
        #[arg(long)]
        venus: bool,

        /// Use an external classic resampler executable (for example straycat-rs)
        #[arg(long)]
        resampler: Option<PathBuf>,

        /// Ignore instrumental wave parts while diagnosing vocal rendering
        #[arg(long)]
        vocal_only: bool,
    },
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenderOutputFormat {
    Auto,
    Wav16,
    Wav24,
    Wav32Float,
    Flac16,
    Flac24,
    RawF32,
}

impl RenderOutputFormat {
    pub(crate) fn resolve(self, output: &std::path::Path) -> Result<AudioExportFormat, String> {
        let format = match self {
            Self::Auto => AudioExportFormat::from_extension(
                output
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .unwrap_or("wav"),
            ),
            Self::Wav16 => AudioExportFormat::Wav16,
            Self::Wav24 => AudioExportFormat::Wav24,
            Self::Wav32Float => AudioExportFormat::Wav32Float,
            Self::Flac16 => AudioExportFormat::Flac16,
            Self::Flac24 => AudioExportFormat::Flac24,
            Self::RawF32 => AudioExportFormat::RawF32,
        };
        if self != Self::Auto {
            let extension = output
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !extension.is_empty() && extension != format.extension() {
                return Err(format!(
                    "a extensão .{extension} não corresponde ao formato {}; use .{} ou --format auto",
                    format.display_name(),
                    format.extension()
                ));
            }
        }
        Ok(format)
    }
}

pub(crate) fn execute_command(
    command: Commands,
    json_output: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    match command {
        Commands::Gui => unreachable!("GUI command is handled by main"),

        Commands::VoicebankInfo { path, alias, pitch } => {
            let vb = Voicebank::new(&path)?;
            if json_output {
                let aliases = vb
                    .entries
                    .iter()
                    .take(10)
                    .map(|(alias, entry)| {
                        json!({
                            "alias": alias,
                            "wav": entry.wav_filename,
                            "offset_ms": entry.offset,
                            "preutterance_ms": entry.preutterance,
                        })
                    })
                    .collect::<Vec<_>>();
                let resolution = alias.as_deref().map(|alias| {
                    serde_json::to_value(vb.alias_resolution_report(alias, &pitch))
                        .expect("alias resolution report is serializable")
                });
                print_json(&json!({
                    "path": path,
                    "name": vb.name,
                    "author": vb.author,
                    "entry_count": vb.entries.len(),
                    "aliases": aliases,
                    "resolution": resolution,
                }))?;
            } else {
                kamafeu::terminal_log::out_header("Voicebank", &vb.name);
                kamafeu::terminal_log::out_kv("Author", &vb.author);
                kamafeu::terminal_log::out_kv("Entries", vb.entries.len());
                if let Some(alias) = alias {
                    let report = vb.alias_resolution_report(&alias, &pitch);
                    match report.resolved_alias {
                        Some(resolved) => {
                            kamafeu::terminal_log::out_status(
                                "OK",
                                "Resolution",
                                format!(
                                    "{} @ {} -> {} / {} (preutter {}ms, overlap {}ms)",
                                    report.requested_alias,
                                    report.pitch,
                                    resolved,
                                    report.wav_filename.unwrap_or_default(),
                                    report.preutterance_ms.unwrap_or_default(),
                                    report.overlap_ms.unwrap_or_default()
                                ),
                            );
                        }
                        None => kamafeu::terminal_log::out_status(
                            "WARN",
                            "Resolution",
                            format!(
                                "{} @ {} -> {}",
                                report.requested_alias,
                                report.pitch,
                                report.reason.unwrap_or_else(|| "not resolved".to_string())
                            ),
                        ),
                    }
                }
            }
        }

        Commands::Voicebanks {
            paths,
            include_default,
        } => {
            let catalog = voicebank_catalog_json(paths, include_default);
            if json_output {
                print_json(&catalog)?;
            } else {
                let directories = catalog["directories"].as_array();
                let singers = catalog["voicebanks"].as_array();
                kamafeu::terminal_log::out_header(
                    "Voicebank catalog",
                    format!("{} directories scanned", directories.map_or(0, Vec::len)),
                );
                if let Some(directories) = directories {
                    for directory in directories {
                        if let Some(path) = directory.as_str() {
                            kamafeu::terminal_log::out_list(path);
                        }
                    }
                }
                kamafeu::terminal_log::out_kv("Voicebanks", singers.map_or(0, Vec::len));
                if let Some(singers) = singers {
                    for singer in singers {
                        kamafeu::terminal_log::out_status(
                            "OK",
                            singer["name"].as_str().unwrap_or("Unknown"),
                            format!(
                                "{} | {} | {}",
                                singer["voice_type"].as_str().unwrap_or("Unknown"),
                                singer["author"].as_str().unwrap_or("Unknown"),
                                singer["path"].as_str().unwrap_or(""),
                            ),
                        );
                    }
                }
            }
        }

        Commands::ValidateVoicebank { path } => {
            let vb = Voicebank::new(&path)?;
            let report = vb.diagnostic_report();
            if json_output {
                let issues = report
                    .issues
                    .iter()
                    .map(|issue| {
                        json!({
                            "alias": issue.alias,
                            "wav": issue.wav_filename,
                            "detail": issue.detail,
                            "kind": format!("{:?}", issue.kind),
                            "suggestion": issue.suggestion(),
                        })
                    })
                    .collect::<Vec<_>>();
                print_json(&json!({
                    "path": path,
                    "name": vb.name,
                    "healthy": report.is_healthy(),
                    "entries": report.entry_count,
                    "unique_wavs": report.unique_wav_count,
                    "readable_wavs": report.readable_wav_count,
                    "missing_wavs": report.missing_wav_count,
                    "invalid_wavs": report.invalid_wav_count,
                    "empty_wavs": report.empty_wav_count,
                    "invalid_oto_timing": report.invalid_oto_timing_count,
                    "sample_rates": report.sample_rates,
                    "issues": issues,
                }))?;
            } else {
                kamafeu::terminal_log::out_header("Voicebank validation", &vb.name);
                kamafeu::terminal_log::out_kv("Entries", report.entry_count);
                kamafeu::terminal_log::out_kv("Unique WAV", report.unique_wav_count);
                kamafeu::terminal_log::out_kv("Readable WAV", report.readable_wav_count);
                kamafeu::terminal_log::out_kv("Missing WAV", report.missing_wav_count);
                kamafeu::terminal_log::out_kv("Invalid WAV", report.invalid_wav_count);
                kamafeu::terminal_log::out_kv("Empty WAV", report.empty_wav_count);
                kamafeu::terminal_log::out_kv("Invalid oto", report.invalid_oto_timing_count);
                if report.sample_rates.is_empty() {
                    kamafeu::terminal_log::out_kv("Sample rates", "none");
                } else {
                    let sample_rates = report
                        .sample_rates
                        .iter()
                        .map(|(rate, count)| format!("{rate} Hz ({count})"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    kamafeu::terminal_log::out_kv("Sample rates", sample_rates);
                }
                if report.is_healthy() {
                    kamafeu::terminal_log::out_status("OK", "Result", "healthy");
                } else {
                    kamafeu::terminal_log::out_status(
                        "WARN",
                        "Result",
                        format!("{} issue(s)", report.issues.len()),
                    );
                    for issue in &report.issues {
                        kamafeu::terminal_log::out_list(format!(
                            "{} -> {}: {} (hint: {})",
                            issue.alias,
                            issue.wav_filename,
                            issue.detail,
                            issue.suggestion()
                        ));
                    }
                }
            }
            if !report.is_healthy() {
                return Err(
                    Error::new(ErrorKind::InvalidData, "voicebank validation failed").into(),
                );
            }
        }

        Commands::MigrateVoicebank {
            path,
            destination,
            profile,
            mapping,
            midi,
        } => {
            let source = Voicebank::new(&path)?;
            let phonetic_profile: kamafeu::voicebank::native::PhoneticProfile =
                serde_json::from_slice(&fs::read(&profile)?)?;
            let phone_mappings = if let Some(mapping_path) = mapping {
                serde_json::from_slice::<std::collections::BTreeMap<String, Vec<String>>>(
                    &fs::read(mapping_path)?,
                )?
            } else {
                std::collections::BTreeMap::new()
            };
            let slug: String = source
                .name
                .chars()
                .map(|character| {
                    if character.is_ascii_alphanumeric() {
                        character.to_ascii_lowercase()
                    } else {
                        '-'
                    }
                })
                .collect();
            let slug = slug.trim_matches('-');
            let slug = if slug.is_empty() { "voicebank" } else { slug };
            let options = kamafeu::voicebank::migration::LegacyMigrationOptions {
                voice_id: format!("org.kamafeu.voice.{slug}"),
                bank_id: format!("org.kamafeu.voice.{slug}.native"),
                bank_version: "0.1.0".into(),
                display_name: format!("{} · Nativa (rascunho)", source.name),
                publisher: if source.author.trim().is_empty() {
                    "Autor não informado".into()
                } else {
                    source.author.clone()
                },
                profile: phonetic_profile,
                style_id: "natural".into(),
                style_display_name: "Natural".into(),
                layer_id: format!("natural-midi-{midi}"),
                recorded_midi: midi,
                phone_mappings,
            };
            let report = kamafeu::voicebank::migration::migrate_legacy_voicebank_to_copy(
                &source,
                &destination,
                &options,
            )?;
            if json_output {
                print_json(&serde_json::to_value(report)?)?;
            } else {
                println!(
                    "KFV 2 draft: {}\nUnits: {} | skipped entries: {} | copied assets: {}\nContent SHA-256: {}\nReview migration_report.json in the output directory before using or distributing this draft.",
                    report.destination.display(),
                    report.migrated_units,
                    report.skipped_entries,
                    report.copied_assets,
                    report.content_sha256,
                );
            }
        }

        Commands::ProjectInfo { path } => {
            let project = load_project(&path)?;
            let note_count: usize = project.parts.iter().map(|part| part.notes.len()).sum();
            let duration_ms = project
                .parts
                .iter()
                .flat_map(|part| {
                    part.notes.iter().map(move |note| {
                        part.position_ms + note.position_ms + note.duration_ms.max(0.0)
                    })
                })
                .chain(
                    project
                        .wave_parts
                        .iter()
                        .map(|wave| wave.position_ms + wave.duration_ms.max(0.0)),
                )
                .fold(0.0_f64, f64::max);
            let tracks = project
                .tracks
                .iter()
                .enumerate()
                .map(|(index, track)| {
                    let track_notes: usize = project
                        .parts
                        .iter()
                        .filter(|part| part.track_index == index)
                        .map(|part| part.notes.len())
                        .sum();
                    (index, &track.name, track_notes)
                })
                .collect::<Vec<_>>();
            if json_output {
                print_json(&json!({
                    "path": path,
                    "name": project.name,
                    "bpm": project.bpm,
                    "time_signature": format!("{}/{}", project.time_signature_numerator, project.time_signature_denominator),
                    "track_count": project.tracks.len(),
                    "voice_part_count": project.parts.len(),
                    "wave_part_count": project.wave_parts.len(),
                    "section_count": project.sections.len(),
                    "note_count": note_count,
                    "duration_ms": duration_ms,
                    "tracks": tracks.iter().map(|(index, name, notes)| json!({
                        "index": index,
                        "name": name,
                        "note_count": notes,
                    })).collect::<Vec<_>>(),
                }))?;
            } else {
                kamafeu::terminal_log::out_header("Project", &project.name);
                kamafeu::terminal_log::out_kv("Tempo", format!("{:.2} BPM", project.bpm));
                kamafeu::terminal_log::out_kv(
                    "Time signature",
                    format!(
                        "{}/{}",
                        project.time_signature_numerator, project.time_signature_denominator
                    ),
                );
                kamafeu::terminal_log::out_kv("Tracks", project.tracks.len());
                kamafeu::terminal_log::out_kv("Voice parts", project.parts.len());
                kamafeu::terminal_log::out_kv("Wave parts", project.wave_parts.len());
                kamafeu::terminal_log::out_kv("Sections", project.sections.len());
                kamafeu::terminal_log::out_kv("Notes", note_count);
                kamafeu::terminal_log::out_kv("Duration", format!("{:.2}s", duration_ms / 1000.0));
                for (index, name, track_notes) in tracks {
                    kamafeu::terminal_log::out_list(format!(
                        "{}. {} ({} notes)",
                        index + 1,
                        name,
                        track_notes
                    ));
                }
            }
        }

        Commands::Diff { before, after } => {
            let before_project = load_project(&before)?;
            let after_project = load_project(&after)?;
            let diff = kamafeu::project::ProjectDiff::between(&before_project, &after_project);
            if json_output {
                print_json(&serde_json::to_value(&diff)?)?;
            } else {
                kamafeu::terminal_log::out_header(
                    "Project diff",
                    format!("{} -> {}", before.display(), after.display()),
                );
                kamafeu::terminal_log::out_kv("Metadata", diff.changed_project_metadata);
                kamafeu::terminal_log::out_kv("Arrangement", diff.changed_arrangement);
                kamafeu::terminal_log::out_kv("Render settings", diff.changed_render_settings);
                kamafeu::terminal_log::out_kv("Notes added", diff.added_notes);
                kamafeu::terminal_log::out_kv("Notes removed", diff.removed_notes);
                kamafeu::terminal_log::out_kv("Notes changed", diff.changed_notes);
                kamafeu::terminal_log::out_kv("Phoneme overrides", diff.changed_phoneme_overrides);
                kamafeu::terminal_log::out_kv("Wave parts added", diff.added_wave_parts);
                kamafeu::terminal_log::out_kv("Wave parts removed", diff.removed_wave_parts);
                kamafeu::terminal_log::out_kv("Wave parts changed", diff.changed_wave_parts);
                kamafeu::terminal_log::out_status(
                    "OK",
                    "Result",
                    if diff.is_empty() {
                        "identical"
                    } else {
                        "changed"
                    },
                );
            }
        }

        Commands::ProvenanceInfo { path } => {
            let contents = fs::read_to_string(&path)?;
            let provenance: RenderProvenance = serde_json::from_str(&contents)
                .map_err(|error| Error::new(ErrorKind::InvalidData, error))?;
            if json_output {
                print_json(&serde_json::to_value(&provenance)?)?;
            } else {
                kamafeu::terminal_log::out_header("Render provenance", &path.display());
                kamafeu::terminal_log::out_kv("Pipeline", provenance.pipeline_version);
                kamafeu::terminal_log::out_kv("Schema", provenance.schema);
                kamafeu::terminal_log::out_kv("Resampler", provenance.resampler);
                kamafeu::terminal_log::out_kv("Wavtool", provenance.wavtool);
                kamafeu::terminal_log::out_kv("Cache", provenance.cache_hit);
                kamafeu::terminal_log::out_kv("Artifacts", provenance.artifacts.len());
                kamafeu::terminal_log::out_kv(
                    "Timing records",
                    provenance.timing_diagnostics.len(),
                );
                kamafeu::terminal_log::out_kv(
                    "Timing boundaries",
                    provenance.timing_boundary_diagnostics.len(),
                );
                kamafeu::terminal_log::out_kv("Warnings", provenance.warnings.len());
            }
        }

        Commands::ValidateProject {
            path,
            fail_on_warning,
            extensions_path,
        } => {
            let report = project_validation_json(&path, extensions_path.as_ref())?;
            if json_output {
                print_json(&report)?;
            } else {
                kamafeu::terminal_log::out_header("Project validation", path.display());
                kamafeu::terminal_log::out_kv("Tracks", &report["track_count"]);
                kamafeu::terminal_log::out_kv("Voice parts", &report["voice_part_count"]);
                kamafeu::terminal_log::out_kv("Wave parts", &report["wave_part_count"]);
                kamafeu::terminal_log::out_kv("Notes", &report["note_count"]);
                if report["valid"].as_bool() == Some(true) {
                    kamafeu::terminal_log::out_status("OK", "Result", "valid");
                } else {
                    kamafeu::terminal_log::out_status("ERROR", "Result", "invalid");
                    for issue in report["issues"].as_array().into_iter().flatten() {
                        kamafeu::terminal_log::out_list(format!(
                            "[{}] {}: {}{}",
                            issue["severity"].as_str().unwrap_or("unknown"),
                            issue["location"].as_str().unwrap_or("project"),
                            issue["detail"].as_str().unwrap_or("unknown issue"),
                            issue["suggestion"]
                                .as_str()
                                .map(|s| format!(" (hint: {s})"))
                                .unwrap_or_default()
                        ));
                    }
                }
                for diagnostic in report["extension_diagnostics"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    kamafeu::terminal_log::out_list(format!("[warning] extension: {diagnostic}"));
                }
            }
            let has_warnings = report["issues"].as_array().is_some_and(|issues| {
                issues
                    .iter()
                    .any(|issue| issue["severity"].as_str() == Some("warning"))
            }) || report["extension_diagnostics"]
                .as_array()
                .is_some_and(|diagnostics| !diagnostics.is_empty());
            if report["valid"].as_bool() != Some(true) || (fail_on_warning && has_warnings) {
                return Err(Error::new(ErrorKind::InvalidData, "project validation failed").into());
            }
        }

        Commands::Convert {
            input,
            output,
            fail_on_loss,
        } => {
            let report = convert_project(&input, &output)?;
            if json_output {
                print_json(&report)?;
            } else {
                kamafeu::terminal_log::out_header(
                    "Conversion",
                    format!("{} -> {}", input.display(), output.display()),
                );
                let warnings = report["warnings"].as_array().cloned().unwrap_or_default();
                if warnings.is_empty() {
                    kamafeu::terminal_log::out_status("OK", "Audit", "musical data preserved");
                } else {
                    kamafeu::terminal_log::out_status("WARN", "Audit", "conversion warnings");
                    for warning in warnings {
                        if let Some(warning) = warning.as_str() {
                            kamafeu::terminal_log::out_list(warning);
                        }
                    }
                }
            }
            if fail_on_loss && report["tracked_features_preserved"].as_bool() != Some(true) {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "a auditoria detectou dados musicais alterados; o arquivo de destino foi criado, mas a conversão falhou em modo --fail-on-loss",
                )
                .into());
            }
        }

        Commands::Extensions {
            path,
            verify_wasm,
            grant_permissions,
            format_filter,
            phonemizer_filter,
            invoke_id,
            invoke_export,
            invoke_argument,
            invoke_bytes,
            invoke_parameters,
        } => {
            let discovery = discover(&path);
            let built_ins = built_in_capabilities();
            let policy = permission_policy(grant_permissions);
            if let Some(invoke_id) = invoke_id {
                let extension = discovery
                    .extensions
                    .iter()
                    .find(|extension| extension.manifest.id == invoke_id)
                    .ok_or_else(|| {
                        Error::new(
                            ErrorKind::NotFound,
                            format!("extensão não encontrada: {invoke_id}"),
                        )
                    })?;
                let parameters = parse_extension_parameters(&invoke_parameters)?;
                if invoke_bytes {
                    let output = kamafeu::extensions::invoke_wasm_bytes(
                        extension,
                        &policy,
                        &invoke_export,
                        invoke_argument,
                        &parameters,
                    )
                    .map_err(Error::other)?;
                    print_json(&json!({
                        "id": invoke_id,
                        "export": invoke_export,
                        "argument": invoke_argument,
                        "bytes_length": output.len(),
                        "utf8": String::from_utf8_lossy(&output),
                        "hex": output.iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
                    }))?;
                } else {
                    let output = kamafeu::extensions::invoke_wasm_i32_with_parameters(
                        extension,
                        &policy,
                        &invoke_export,
                        invoke_argument,
                        &parameters,
                    )
                    .map_err(Error::other)?;
                    print_json(&json!({
                        "id": invoke_id,
                        "export": invoke_export,
                        "argument": invoke_argument,
                        "result": output,
                    }))?;
                }
                return Ok(());
            }
            let matches_filter = |extension: &&DiscoveredExtension| {
                format_filter
                    .as_deref()
                    .is_none_or(|value| extension.manifest.formats.contains(value))
                    && phonemizer_filter
                        .as_deref()
                        .is_none_or(|value| extension.manifest.phonemizers.contains(value))
            };
            let wasm_verification =
                verify_wasm.then(|| wasm_verification_json(&discovery.extensions, &policy));
            if json_output {
                print_json(&json!({
                    "path": path,
                    "built_in_capabilities": built_ins.iter().map(|capability| json!({
                        "id": capability.id,
                        "name": capability.name,
                        "kind": capability.kind,
                        "description": capability.description,
                    })).collect::<Vec<_>>(),
                    "format_filter": format_filter,
                    "phonemizer_filter": phonemizer_filter,
                    "extensions": discovery.extensions.iter().filter(matches_filter).map(|extension| json!({
                        "manifest_path": extension.manifest_path,
                        "manifest_fingerprint": extension
                            .render_identity()
                            .ok()
                            .map(|identity| identity.manifest_fingerprint),
                        "id": extension.manifest.id,
                        "name": extension.manifest.name,
                        "version": extension.manifest.version,
                        "api_version": extension.manifest.api_version,
                        "kind": extension.manifest.kind,
                        "capabilities": extension.manifest.capabilities,
                        "formats": extension.manifest.formats,
                        "phonemizers": extension.manifest.phonemizers,
                        "permissions": extension.manifest.permissions,
                        "platforms": extension.manifest.platforms,
                        "limitations": extension.manifest.limitations,
                        "parameters": extension.manifest.parameters,
                        "entrypoint": extension.manifest.entrypoint,
                        "entrypoint_status": extension_entrypoint_status(extension),
                        "platform_compatible": extension
                            .manifest
                            .supports_platform(kamafeu::extensions::current_platform()),
                        "description": extension.manifest.description,
                    })).collect::<Vec<_>>(),
                    "diagnostics": discovery.diagnostics,
                    "diagnostic_records": discovery.diagnostic_records,
                    "wasm_verification": wasm_verification,
                }))?;
            } else {
                kamafeu::terminal_log::out_header("Kamafeu extensions", path.display());
                kamafeu::terminal_log::out_status("INFO", "Built-in", "capabilities");
                for capability in built_ins {
                    kamafeu::terminal_log::out_list(format!(
                        "{} ({:?}) [{}]",
                        capability.name, capability.kind, capability.id
                    ));
                }
                if discovery.extensions.is_empty() {
                    kamafeu::terminal_log::out_status("INFO", "Extensions", "none found");
                }
                for extension in discovery.extensions.iter().filter(matches_filter) {
                    kamafeu::terminal_log::out_status(
                        "OK",
                        &extension.manifest.name,
                        format!(
                            "{} ({:?}) [{}]",
                            extension.manifest.version,
                            extension.manifest.kind,
                            extension.manifest.id
                        ),
                    );
                    kamafeu::terminal_log::out_kv(
                        "Entrypoint",
                        format!(
                            "{} ({})",
                            extension
                                .manifest
                                .entrypoint
                                .as_deref()
                                .unwrap_or("não declarado"),
                            extension_entrypoint_status(extension)
                        ),
                    );
                    if !extension.manifest.limitations.is_empty() {
                        kamafeu::terminal_log::out_kv(
                            "Limitations",
                            extension.manifest.limitations.join("; "),
                        );
                    }
                }
                if !discovery.diagnostics.is_empty() {
                    kamafeu::terminal_log::out_status("WARN", "Diagnostics", "extension issues");
                    for diagnostic in discovery.diagnostics {
                        kamafeu::terminal_log::out_list(diagnostic);
                    }
                }
                if let Some(results) = wasm_verification {
                    kamafeu::terminal_log::out_status("INFO", "WASM", "verification");
                    for result in results {
                        let id = result["id"].as_str().unwrap_or("unknown");
                        if result["ok"].as_bool() == Some(true) {
                            kamafeu::terminal_log::out_status("OK", id, "verified");
                        } else {
                            kamafeu::terminal_log::out_status(
                                "ERROR",
                                id,
                                result["error"].as_str().unwrap_or("unknown error"),
                            );
                        }
                    }
                }
            }
        }

        Commands::PlatformInfo => {
            let matrix = platform_capability_matrix();
            if json_output {
                print_json(&json!({
                    "current_platform": kamafeu::extensions::current_platform(),
                    "capabilities": matrix,
                }))?;
            } else {
                kamafeu::terminal_log::out_header(
                    "Platform",
                    kamafeu::extensions::current_platform(),
                );
                if kamafeu::terminal_log::is_verbose() {
                    for capability in matrix {
                        kamafeu::terminal_log::out_status(
                            if capability.desktop { "OK" } else { "WARN" },
                            &capability.id,
                            format!(
                                "desktop={} android={} wasm={} | {}",
                                capability.desktop,
                                capability.android,
                                capability.wasm,
                                capability.note
                            ),
                        );
                    }
                } else {
                    let available = matrix
                        .iter()
                        .filter(|capability| capability.desktop)
                        .count();
                    kamafeu::terminal_log::out_status(
                        "OK",
                        "Capabilities",
                        format!(
                            "{available}/{} available; use KAMAFEU_LOG=verbose for details",
                            matrix.len()
                        ),
                    );
                }
            }
        }

        Commands::CacheInfo => {
            let report = cache_info_json();
            if json_output {
                print_json(&report)?;
            } else {
                kamafeu::terminal_log::out_header(
                    "Render cache",
                    report["directory"].as_str().unwrap_or(""),
                );
                kamafeu::terminal_log::out_kv("Disk files", &report["disk_file_count"]);
                kamafeu::terminal_log::out_kv(
                    "Disk size",
                    format!("{} bytes", report["disk_bytes"]),
                );
                kamafeu::terminal_log::out_kv(
                    "Memory",
                    format!(
                        "{} entries / {} samples",
                        report["memory_entries"], report["memory_samples"]
                    ),
                );
                kamafeu::terminal_log::out_kv(
                    "Stats",
                    format!(
                        "{} hit(s), {} miss(es), {} render(s)",
                        report["hits"], report["misses"], report["renders"]
                    ),
                );
            }
        }

        Commands::CachePrune { days } => {
            let removed = kamafeu::renderer::resampler_cache::cleanup_older_than(days)?;
            if json_output {
                print_json(&json!({ "days": days, "removed": removed }))?;
            } else {
                kamafeu::terminal_log::out_status(
                    "OK",
                    "Cache",
                    format!("removed {removed} file(s) older than {days} day(s)"),
                );
            }
        }

        Commands::Automation => run_automation()?,

        #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
        Commands::Mcp { workspace_root } => run_mcp(workspace_root)?,

        Commands::GenSample { path } => {
            kamafeu::terminal_log::out_header("Sample voicebank", path.display());
            fs::create_dir_all(&path)?;

            let char_txt = "name=Kamafeu Sample Synth\nauthor=Kamafeu Team\n";
            fs::write(path.join("character.txt"), char_txt)?;

            let vowels = [
                ("ka", 261.63),
                ("ki", 293.66),
                ("ku", 329.63),
                ("ke", 349.23),
                ("ko", 392.00),
            ];

            let sample_rate = 44100;
            let mut oto_lines = Vec::new();

            for &(name, freq) in &vowels {
                let filename = format!("{}.wav", name);
                let wav_path = path.join(&filename);

                let spec = hound::WavSpec {
                    channels: 1,
                    sample_rate: sample_rate as u32,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                };

                let mut writer = hound::WavWriter::create(&wav_path, spec)?;
                let duration_sec = 1.0;
                let total_samples = (sample_rate as f64 * duration_sec) as usize;

                for i in 0..total_samples {
                    let t = i as f64 / sample_rate as f64;
                    let sample_val = 0.6 * (2.0 * std::f64::consts::PI * freq * t).sin()
                        + 0.3 * (2.0 * std::f64::consts::PI * freq * 2.0 * t).sin()
                        + 0.1 * (2.0 * std::f64::consts::PI * freq * 3.0 * t).sin();

                    let sample_i16 = (sample_val * i16::MAX as f64) as i16;
                    writer.write_sample(sample_i16)?;
                }
                writer.finalize()?;

                oto_lines.push(format!("{}=,10,50,-100,30,15", filename));
            }

            fs::write(path.join("oto.ini"), oto_lines.join("\n"))?;

            kamafeu::terminal_log::out_status("OK", "Result", "sample voicebank created");
            kamafeu::terminal_log::out_kv("Files", "character.txt, oto.ini, ka.wav..ko.wav");
        }

        Commands::Render {
            voicebank,
            input,
            output,
            format,
            dither,
            sample_rate,
            venus,
            resampler,
            vocal_only,
        } => {
            let summary = render_project_to_file(
                &voicebank,
                &input,
                &output,
                format,
                dither,
                sample_rate,
                venus,
                resampler,
                vocal_only,
            )?;
            if json_output {
                print_json(&render_summary_json(&summary))?;
            } else {
                kamafeu::terminal_log::out_header("Render", summary.output.display());
                kamafeu::terminal_log::out_kv(
                    "Notes",
                    format!("{} at {}Hz", summary.note_count, summary.sample_rate),
                );
                kamafeu::terminal_log::out_kv(
                    "Output",
                    format!(
                        "{} ({} frames, {} channel(s))",
                        summary.format.display_name(),
                        summary.frame_count,
                        summary.channels
                    ),
                );
                kamafeu::terminal_log::out_kv(
                    "Audio",
                    format!(
                        "peak {:.4}, RMS {:.4}, {} clipped sample(s), {}",
                        summary.diagnostics.peak,
                        summary.diagnostics.rms,
                        summary.diagnostics.clipped_samples,
                        if summary.silent { "silent" } else { "audible" }
                    ),
                );
            }
        }
    }

    Ok(())
}

pub(crate) fn print_json(value: &Value) -> Result<(), serde_json::Error> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

pub(crate) fn load_project(path: &PathBuf) -> Result<UProject, Box<dyn std::error::Error>> {
    default_project_format_registry().load_file(path)
}

pub(crate) fn save_project(
    project: &UProject,
    path: &PathBuf,
) -> Result<(), Box<dyn std::error::Error>> {
    default_project_format_registry().save_file(project, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use automation::{
        execute_mcp_tool, execute_mcp_tool_with_root, handle_automation_request,
        mcp_tool_annotations, mcp_tools, AutomationPitchPoint, AutomationRequest, KamafeuMcpServer,
    };
    use kamafeu::extensions::{ExtensionKind, ExtensionManifest, EXTENSION_API_VERSION};
    use kamafeu::project::model::UNote;
    use reports::{extension_catalog_json, invoke_extension_json, ConversionFingerprint};

    #[test]
    fn extension_cli_parameters_parse_json_and_reject_duplicates() {
        let parameters = parse_extension_parameters(&[
            "mix=0.75".to_string(),
            "enabled=true".to_string(),
            "mode=fast".to_string(),
        ])
        .expect("parse extension parameters");
        assert_eq!(parameters["mix"], json!(0.75));
        assert_eq!(parameters["enabled"], json!(true));
        assert_eq!(parameters["mode"], json!("fast"));

        let duplicate = parse_extension_parameters(&["mix=1".to_string(), "mix=2".to_string()])
            .expect_err("duplicate parameters must be rejected");
        assert!(duplicate.to_string().contains("duplicado"));
    }

    #[test]
    fn automation_extension_invocation_returns_structured_bytes() {
        let directory = tempfile::tempdir().expect("temporary automation extension directory");
        let extension_dir = directory.path().join("example");
        std::fs::create_dir(&extension_dir).expect("extension directory");
        std::fs::write(
            extension_dir.join("kamafeu-extension.json"),
            serde_json::to_vec(&json!({
                "id": "org.kamafeu.automation-test",
                "name": "Automation test",
                "version": "0.1.0",
                "api_version": 1,
                "kind": "analysis",
                "permissions": [],
                "parameters": {
                    "mix": {"kind": "number", "minimum": 0.0, "maximum": 1.0}
                },
                "entrypoint": "plugin.wasm"
            }))
            .expect("manifest JSON"),
        )
        .expect("manifest");
        let module = wat::parse_str(
            r#"(module
                (memory (export "memory") 1)
                (data (i32.const 0) "hello")
                (func (export "kamafeu_extension_api_version") (result i32) i32.const 1)
                (func (export "analyze") (param i32) (result i64) i64.const 5)
            )"#,
        )
        .expect("WAT fixture");
        std::fs::write(extension_dir.join("plugin.wasm"), module).expect("plugin");

        let mut parameters = serde_json::Map::new();
        parameters.insert("mix".to_string(), json!(0.5));
        let param_error = invoke_extension_json(
            directory.path(),
            "org.kamafeu.automation-test",
            "analyze",
            0,
            true,
            &[],
            &parameters,
        )
        .expect_err("non-empty WASM parameters must be rejected instead of silently dropped");
        assert!(param_error
            .to_string()
            .contains("não suporta passagem de parâmetros"));

        let result = invoke_extension_json(
            directory.path(),
            "org.kamafeu.automation-test",
            "analyze",
            0,
            true,
            &[],
            &serde_json::Map::new(),
        )
        .expect("automation invocation");
        assert_eq!(result["bytes_length"], json!(5));
        assert_eq!(result["utf8"], json!("hello"));
        assert_eq!(result["hex"], json!("68656c6c6f"));
    }

    #[test]
    fn extension_catalog_reports_entrypoint_states_without_execution() {
        let directory = tempfile::tempdir().expect("temporary extension directory");
        let manifest_path = directory.path().join("kamafeu-extension.json");
        let wasm = directory.path().join("plugin.wasm");
        std::fs::write(&wasm, [0_u8]).expect("entrypoint fixture");
        let mut extension = DiscoveredExtension {
            manifest_path,
            manifest: ExtensionManifest {
                id: "org.kamafeu.catalog-test".to_string(),
                name: "Catalog test".to_string(),
                version: "0.1.0".to_string(),
                api_version: EXTENSION_API_VERSION,
                abi_min_version: None,
                abi_max_version: None,
                kind: ExtensionKind::Analysis,
                capabilities: Default::default(),
                formats: Default::default(),
                phonemizers: Default::default(),
                permissions: Default::default(),
                platforms: Default::default(),
                limitations: Default::default(),
                parameters: Default::default(),
                description: String::new(),
                entrypoint: Some("plugin.wasm".to_string()),
            },
        };
        std::fs::write(
            &extension.manifest_path,
            serde_json::to_vec(&extension.manifest).expect("catalog manifest"),
        )
        .expect("catalog manifest file");
        let invalid_dir = directory.path().join("invalid");
        std::fs::create_dir_all(&invalid_dir).expect("invalid extension directory");
        std::fs::write(invalid_dir.join("kamafeu-extension.json"), "{not json}")
            .expect("invalid manifest fixture");
        let catalog =
            extension_catalog_json(&directory.path().to_path_buf(), false, &[], None, None);
        let catalog_extension = &catalog["extensions"][0];
        assert_eq!(catalog_extension["id"], "org.kamafeu.catalog-test");
        assert_eq!(catalog_extension["version"], "0.1.0");
        assert_eq!(catalog_extension["limitations"], json!([]));
        assert!(catalog_extension["manifest_fingerprint"].is_string());
        assert_eq!(catalog["diagnostic_records"].as_array().unwrap().len(), 1);
        assert!(catalog["diagnostic_records"][0]["manifest_path"]
            .as_str()
            .unwrap()
            .ends_with("invalid/kamafeu-extension.json"));
        assert_eq!(extension_entrypoint_status(&extension), "available");
        extension.manifest.entrypoint = Some("missing.wasm".to_string());
        assert_eq!(extension_entrypoint_status(&extension), "missing");
        extension.manifest.entrypoint = Some("plugin.txt".to_string());
        assert_eq!(extension_entrypoint_status(&extension), "not_wasm");
        extension.manifest.entrypoint = None;
        assert_eq!(extension_entrypoint_status(&extension), "not_declared");
    }

    #[test]
    fn converts_between_native_and_interchange_formats() {
        let directory = tempfile::tempdir().expect("temporary project directory");
        let aps = directory.path().join("source.aps");
        let ufdata = directory.path().join("converted.ufdata");
        let mut project = UProject {
            name: "CLI conversion".to_string(),
            ..UProject::default()
        };
        let mut note = UNote::new("a", "C4", 0.0, 500.0);
        note.phoneme_overrides
            .push(kamafeu::project::UPhonemeOverride {
                index: 0,
                phoneme: Some("k a".into()),
                ..Default::default()
            });
        project.parts[0].notes.push(note);

        save_project(&project, &aps).expect("save APS");
        let loaded = load_project(&aps).expect("load APS");
        save_project(&loaded, &ufdata).expect("save UFData");
        let converted = load_project(&ufdata).expect("load UFData");

        assert_eq!(converted.parts.len(), 1);
        assert_eq!(converted.parts[0].notes.len(), 1);
        assert_eq!(converted.parts[0].notes[0].lyric, "a");
    }

    #[test]
    fn conversion_reports_source_and_reopened_destination_features() {
        let directory = tempfile::tempdir().expect("temporary conversion directory");
        let input = directory.path().join("source.aps");
        let output = directory.path().join("copy.aps");
        let mut project = UProject::default();
        let mut note = UNote::new("a", "C4", 0.0, 500.0);
        note.phoneme_overrides
            .push(kamafeu::project::UPhonemeOverride {
                index: 0,
                phoneme: Some("k a".into()),
                ..Default::default()
            });
        project.parts[0].notes.push(note);
        save_project(&project, &input).expect("save source");

        let report = convert_project(&input, &output).expect("convert and inspect");
        assert_eq!(report["source"]["note_count"], 1);
        assert_eq!(report["destination"]["note_count"], 1);
        assert_eq!(report["tracked_features_preserved"], true);
    }

    #[test]
    fn conversion_audit_reports_time_signature_loss() {
        let directory = tempfile::tempdir().expect("temporary meter conversion directory");
        let input = directory.path().join("source.aps");
        let output = directory.path().join("converted.ust");
        let mut project = UProject {
            time_signature_numerator: 3,
            time_signature_denominator: 4,
            ..UProject::default()
        };
        project
            .sections
            .push(kamafeu::project::UProjectSection::new(
                "Verse", 0.0, 1_500.0,
            ));
        project
            .extensions
            .push(kamafeu::project::UProjectExtension {
                id: "org.example.transform".into(),
                version: "1.0.0".into(),
                origin: "extensions/transform/manifest.json".into(),
                manifest_fingerprint: "abc".into(),
            });
        let mut note = UNote::new("a", "C4", 0.0, 500.0);
        note.phoneme_overrides
            .push(kamafeu::project::UPhonemeOverride {
                index: 0,
                phoneme: Some("k a".into()),
                ..Default::default()
            });
        project.parts[0].notes.push(note);
        save_project(&project, &input).expect("save source");

        let report = convert_project(&input, &output).expect("convert UST");
        assert_eq!(report["source"]["time_signature"], "3/4");
        assert!(report["warnings"]
            .as_array()
            .is_some_and(|warnings| warnings.iter().any(|warning| {
                warning
                    .as_str()
                    .is_some_and(|warning| warning.contains("compasso"))
            })));
        assert!(report["warnings"]
            .as_array()
            .is_some_and(|warnings| warnings.iter().any(|warning| {
                warning
                    .as_str()
                    .is_some_and(|warning| warning.contains("seções de projeto"))
            })));
        assert!(report["warnings"]
            .as_array()
            .is_some_and(|warnings| warnings.iter().any(|warning| {
                warning
                    .as_str()
                    .is_some_and(|warning| warning.contains("overrides persistidos por fonema"))
            })));
        assert!(report["warnings"]
            .as_array()
            .is_some_and(|warnings| warnings.iter().any(|warning| {
                warning
                    .as_str()
                    .is_some_and(|warning| warning.contains("extensões associadas"))
            })));
    }

    #[test]
    fn conversion_fingerprint_detects_note_content_changes_with_same_count() {
        let mut source = UProject::default();
        source.parts[0]
            .notes
            .push(UNote::new("la", "C4", 0.0, 500.0));
        let mut changed = source.clone();
        changed.parts[0].notes[0].lyric = "li".to_string();

        assert_eq!(
            ConversionFingerprint::from_project(&source).note_count,
            ConversionFingerprint::from_project(&changed).note_count
        );
        assert_ne!(
            ConversionFingerprint::from_project(&source).note_content_signature,
            ConversionFingerprint::from_project(&changed).note_content_signature
        );
    }

    #[test]
    fn convert_cli_accepts_fail_on_loss_for_ci() {
        let cli = Cli::try_parse_from([
            "kamafeu",
            "convert",
            "--fail-on-loss",
            "source.aps",
            "target.ust",
        ])
        .expect("parse strict conversion command");
        assert!(matches!(
            cli.command,
            Some(Commands::Convert {
                fail_on_loss: true,
                ..
            })
        ));
    }

    #[test]
    fn migrate_voicebank_cli_accepts_profile_mapping_and_destination() {
        let cli = Cli::try_parse_from([
            "kamafeu",
            "migrate-voicebank",
            "/voices/legacy",
            "/voices/native-copy",
            "--profile",
            "/profiles/pt-br.json",
            "--mapping",
            "/profiles/aliases.json",
            "--midi",
            "62",
        ])
        .expect("parse oto.ini migration command");
        assert!(matches!(
            cli.command,
            Some(Commands::MigrateVoicebank {
                midi: 62,
                mapping: Some(_),
                ..
            })
        ));
    }

    #[test]
    fn diff_cli_accepts_two_project_revisions() {
        let cli = Cli::try_parse_from(["kamafeu", "diff", "before.aps", "after.aps"])
            .expect("diff command");
        assert!(matches!(cli.command, Some(Commands::Diff { .. })));
    }

    #[test]
    fn automation_diff_is_read_only_and_structured() {
        let directory = tempfile::tempdir().expect("diff directory");
        let before = directory.path().join("before.aps");
        let after = directory.path().join("after.aps");
        let mut changed = UProject::default();
        changed.parts[0]
            .notes
            .push(UNote::new("a", "C4", 0.0, 400.0));
        save_project(&UProject::default(), &before).expect("before");
        save_project(&changed, &after).expect("after");
        let result = handle_automation_request(AutomationRequest::Diff { before, after })
            .expect("diff response");
        assert_eq!(result["added_notes"], serde_json::json!(1));
        assert!(result["changed_notes"].is_number());
    }

    #[test]
    fn project_validation_includes_persisted_extension_diagnostics() {
        let directory = tempfile::tempdir().expect("validation directory");
        let catalog = directory.path().join("extensions");
        std::fs::create_dir_all(&catalog).expect("catalog");
        std::fs::write(
            catalog.join("kamafeu-extension.json"),
            r#"{
                "id": "org.example.validation",
                "name": "Validation extension",
                "version": "1.0.0",
                "api_version": 1,
                "kind": "analysis"
            }"#,
        )
        .expect("manifest");

        let project_path = directory.path().join("project.aps");
        let mut project = UProject::default();
        project
            .extensions
            .push(kamafeu::project::UProjectExtension {
                id: "org.example.validation".into(),
                version: "1.0.0".into(),
                origin: "extensions/kamafeu-extension.json".into(),
                manifest_fingerprint: "stale".into(),
            });
        save_project(&project, &project_path).expect("project");

        let report = project_validation_json(&project_path, Some(&catalog)).expect("report");
        assert!(report["extension_diagnostics"]
            .as_array()
            .is_some_and(|diagnostics| diagnostics.iter().any(|diagnostic| diagnostic
                .as_str()
                .is_some_and(|value| value.contains("alterado")))));
    }

    #[test]
    fn validate_project_cli_accepts_strict_warning_mode() {
        let cli = Cli::try_parse_from([
            "kamafeu",
            "validate-project",
            "--fail-on-warning",
            "song.aps",
        ])
        .expect("parse strict project validation command");
        assert!(matches!(
            cli.command,
            Some(Commands::ValidateProject {
                fail_on_warning: true,
                ..
            })
        ));
    }

    #[test]
    fn automation_returns_structured_project_information() {
        let directory = tempfile::tempdir().expect("temporary project directory");
        let path = directory.path().join("project.aps");
        let mut project = UProject {
            name: "Automation test".to_string(),
            ..UProject::default()
        };
        project.parts[0]
            .notes
            .push(UNote::new("a", "C4", 0.0, 500.0));
        save_project(&project, &path).expect("save project");

        let value = handle_automation_request(AutomationRequest::ProjectInfo { path })
            .expect("automation project info");
        assert_eq!(value["name"], "Automation test");
        assert_eq!(value["note_count"], 1);
    }

    #[test]
    fn voicebank_catalog_discovers_singers_in_explicit_folders() {
        let directory = tempfile::tempdir().expect("temporary singer library");
        let singer = directory.path().join("Test Singer");
        fs::create_dir(&singer).expect("create singer directory");
        fs::write(
            singer.join("character.txt"),
            "name=Automation Singer\nauthor=Kamafeu Tests\n",
        )
        .expect("write singer metadata");

        let catalog = voicebank_catalog_json(vec![directory.path().to_path_buf()], false);
        assert_eq!(catalog["count"], 1);
        assert_eq!(catalog["voicebanks"][0]["name"], "Automation Singer");
        assert_eq!(catalog["voicebanks"][0]["author"], "Kamafeu Tests");
    }

    #[test]
    fn automation_splits_and_applies_lyrics_in_time_order() {
        let directory = tempfile::tempdir().expect("temporary lyric automation directory");
        let input = directory.path().join("source.aps");
        let output = directory.path().join("lyrics.aps");
        let mut project = UProject::default();
        project.parts[0]
            .notes
            .push(UNote::new("old-c", "E4", 1_000.0, 250.0));
        project.parts[0]
            .notes
            .push(UNote::new("old-a", "C4", 0.0, 250.0));
        project.parts[0]
            .notes
            .push(UNote::new("old-b", "D4", 500.0, 250.0));
        save_project(&project, &input).expect("save lyric source");

        let response = handle_automation_request(AutomationRequest::ApplyLyrics {
            input,
            output: output.clone(),
            part_index: 0,
            text: "ka-ma feu".to_string(),
            mode: Some("hyphens_and_spaces".to_string()),
            start_note_index: Some(1),
        })
        .expect("apply lyrics");
        assert_eq!(response["applied_count"], 3);
        let project = load_project(&output).expect("load lyric output");
        assert_eq!(project.parts[0].notes[0].lyric, "feu");
        assert_eq!(project.parts[0].notes[1].lyric, "ka");
        assert_eq!(project.parts[0].notes[2].lyric, "ma");
    }

    #[test]
    fn automation_adds_and_removes_persistent_markers() {
        let directory = tempfile::tempdir().expect("temporary marker automation directory");
        let input = directory.path().join("source.aps");
        let marked = directory.path().join("marked.aps");
        let without_marker = directory.path().join("without-marker.aps");
        save_project(&UProject::default(), &input).expect("save marker source");

        let added = handle_automation_request(AutomationRequest::AddMarker {
            input,
            output: marked.clone(),
            name: "Chorus".to_string(),
            position_ms: 2_000.0,
            color: Some("#00ffaa".to_string()),
        })
        .expect("add marker");
        assert_eq!(added["marker"]["name"], "Chorus");
        assert_eq!(
            load_project(&marked)
                .expect("load marked project")
                .markers
                .len(),
            1
        );

        let removed = handle_automation_request(AutomationRequest::RemoveMarker {
            input: marked,
            output: without_marker.clone(),
            marker_index: 0,
        })
        .expect("remove marker");
        assert_eq!(removed["removed"]["name"], "Chorus");
        assert!(load_project(&without_marker)
            .expect("load marker-free project")
            .markers
            .is_empty());
    }

    #[test]
    fn automation_adds_and_removes_persistent_sections() {
        let directory = tempfile::tempdir().expect("temporary section automation directory");
        let input = directory.path().join("source.aps");
        let sectioned = directory.path().join("sectioned.aps");
        let without_section = directory.path().join("without-section.aps");
        save_project(&UProject::default(), &input).expect("save section source");

        let added = handle_automation_request(AutomationRequest::AddSection {
            input,
            output: sectioned.clone(),
            name: "Chorus".to_string(),
            start_ms: 2_000.0,
            end_ms: 4_000.0,
            color: Some("#00ffaa".to_string()),
        })
        .expect("add section");
        assert_eq!(added["section"]["name"], "Chorus");
        assert_eq!(
            load_project(&sectioned)
                .expect("load sectioned project")
                .sections
                .len(),
            1
        );

        let removed = handle_automation_request(AutomationRequest::RemoveSection {
            input: sectioned,
            output: without_section.clone(),
            section_index: 0,
        })
        .expect("remove section");
        assert_eq!(removed["removed"]["name"], "Chorus");
        assert!(load_project(&without_section)
            .expect("load section-free project")
            .sections
            .is_empty());
    }

    #[test]
    fn automation_can_create_compose_and_retime_a_project() {
        let directory = tempfile::tempdir().expect("temporary automation directory");
        let created = directory.path().join("created.aps");
        let with_note = directory.path().join("with_note.aps");
        let retimed = directory.path().join("retimed.aps");
        let edited = directory.path().join("edited.aps");
        let tuned = directory.path().join("tuned.aps");
        let expressive = directory.path().join("expressive.aps");
        let without_note = directory.path().join("without-note.aps");
        handle_automation_request(AutomationRequest::CreateProject {
            output: created.clone(),
            name: Some("Automation composition".to_string()),
            bpm: Some(120.0),
        })
        .expect("create project");
        handle_automation_request(AutomationRequest::AddNote {
            input: created,
            output: with_note.clone(),
            lyric: "la".to_string(),
            pitch: "C4".to_string(),
            position_ms: 1_000.0,
            duration_ms: 500.0,
            track_index: Some(1),
        })
        .expect("add note");
        let result = handle_automation_request(AutomationRequest::SetTempo {
            input: with_note,
            output: retimed.clone(),
            bpm: 240.0,
        })
        .expect("set tempo");
        assert_eq!(result["time_scale"], 0.5);
        handle_automation_request(AutomationRequest::SetNote {
            input: retimed,
            output: edited.clone(),
            part_index: 1,
            note_index: 0,
            lyric: Some("li".to_string()),
            pitch: Some("D4".to_string()),
        })
        .expect("edit note");
        handle_automation_request(AutomationRequest::SetPitchBend {
            input: edited,
            output: tuned.clone(),
            part_index: 1,
            note_index: 0,
            points: vec![
                AutomationPitchPoint {
                    time_offset_ms: 0.0,
                    pitch_offset_cents: -25.0,
                    shape: "s".to_string(),
                },
                AutomationPitchPoint {
                    time_offset_ms: 250.0,
                    pitch_offset_cents: 0.0,
                    shape: "s".to_string(),
                },
            ],
            snap_first: Some(false),
        })
        .expect("tune note");
        let response = handle_automation_request(AutomationRequest::SetExpression {
            input: tuned,
            output: expressive.clone(),
            part_index: 1,
            note_index: 0,
            dynamics: Some(35.0),
            pitch_delta: None,
            gender: Some(-20.0),
            breathiness: Some(45.0),
            velocity: None,
            modulation: Some(25.0),
            volume: Some(120.0),
            attack: None,
            decay: None,
        })
        .expect("set expression");
        assert_eq!(response["expressions"]["dynamics"], 35.0);
        let project = load_project(&expressive).expect("load retimed project");
        assert_eq!(project.bpm, 240.0);
        assert_eq!(project.parts[1].notes[0].position_ms, 500.0);
        assert_eq!(project.parts[1].notes[0].duration_ms, 250.0);
        assert_eq!(project.parts[1].notes[0].lyric, "li");
        assert_eq!(project.parts[1].notes[0].pitch, "D4");
        assert_eq!(project.parts[1].notes[0].pitch_bend.points.len(), 2);
        assert_eq!(project.parts[1].notes[0].expressions.gender, -20.0);
        assert_eq!(project.parts[1].notes[0].expressions.volume, 120.0);

        let removed = handle_automation_request(AutomationRequest::RemoveNote {
            input: expressive,
            output: without_note.clone(),
            part_index: 1,
            note_index: 0,
        })
        .expect("remove note");
        assert_eq!(removed["removed"]["lyric"], "li");
        assert!(load_project(&without_note)
            .expect("load project without note")
            .parts[1]
            .notes
            .is_empty());
    }

    #[test]
    fn render_format_follows_extension_and_rejects_mismatches() {
        assert_eq!(
            RenderOutputFormat::Auto
                .resolve(std::path::Path::new("mix.flac"))
                .expect("auto flac"),
            AudioExportFormat::Flac16
        );
        assert_eq!(
            RenderOutputFormat::Wav24
                .resolve(std::path::Path::new("mix.wav"))
                .expect("24-bit wav"),
            AudioExportFormat::Wav24
        );
        assert!(RenderOutputFormat::Flac24
            .resolve(std::path::Path::new("mix.wav"))
            .is_err());
    }

    #[test]
    fn automation_adds_an_audio_part_to_the_arrangement() {
        let directory = tempfile::tempdir().expect("temporary audio arrangement directory");
        let input = directory.path().join("source.aps");
        let output = directory.path().join("arrangement.aps");
        let audio_path = directory.path().join("backing.wav");
        kamafeu::renderer::TrackRenderer::save_wav_samples(
            &audio_path,
            &[0.0, 0.1, -0.1, 0.0],
            44_100,
        )
        .expect("backing audio");
        save_project(&UProject::default(), &input).expect("project");

        let result = handle_automation_request(AutomationRequest::AddAudioPart {
            input,
            output: output.clone(),
            file_path: audio_path.clone(),
            position_ms: 250.0,
            track_index: Some(1),
            name: Some("Backing".to_string()),
            volume_db: Some(-3.0),
        })
        .expect("add audio part");
        assert_eq!(result["wave_part_count"], 1);
        let project = load_project(&output).expect("arrangement");
        assert_eq!(project.wave_parts.len(), 1);
        assert_eq!(project.wave_parts[0].name, "Backing");
        assert_eq!(project.wave_parts[0].track_index, 1);
        assert_eq!(project.wave_parts[0].position_ms, 250.0);
        assert_eq!(project.wave_parts[0].volume_db, -3.0);
        assert_eq!(
            project.wave_parts[0].file_path,
            audio_path.to_string_lossy()
        );
    }

    #[test]
    fn mcp_exposes_and_executes_kamafeu_tools() {
        let tools = mcp_tools();
        assert_eq!(tools.len(), 22);
        assert!(tools
            .iter()
            .any(|tool| tool["name"] == "kamafeu_extensions_list"));
        assert!(tools
            .iter()
            .any(|tool| tool["name"] == "kamafeu_extensions_invoke"));
        assert!(!tools
            .iter()
            .any(|tool| tool["name"] == "kamafeu_extensions"));

        let render = tools
            .iter()
            .find(|tool| tool["name"] == "kamafeu_render")
            .expect("render tool");
        assert_eq!(
            render["inputSchema"]["required"],
            json!(["voicebank", "input", "output"])
        );
        assert_eq!(render["inputSchema"]["additionalProperties"], false);
        let result = execute_mcp_tool("cache_info", Default::default());
        assert_eq!(result.is_error, Some(false));
        assert!(result.structured_content.unwrap()["directory"].is_string());

        assert_eq!(mcp_tool_annotations("extensions_list"), (true, false));
        assert_eq!(mcp_tool_annotations("extensions_invoke"), (false, false));
        assert_eq!(mcp_tool_annotations("create_project"), (false, true));
        assert_eq!(mcp_tool_annotations("render"), (false, true));
        assert_eq!(mcp_tool_annotations("add_note"), (false, true));
        assert_eq!(mcp_tool_annotations("cache_prune"), (false, true));
        assert_eq!(mcp_tool_annotations("project_info"), (true, false));
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    #[tokio::test]
    async fn mcp_sdk_initializes_lists_tools_and_runs_project_write() {
        use rmcp::{model::CallToolRequestParams, ServiceExt};

        let (server_transport, client_transport) = tokio::io::duplex(64 * 1024);
        let server_task = tokio::spawn(async move {
            KamafeuMcpServer::new()
                .serve(server_transport)
                .await
                .expect("start MCP server")
                .waiting()
                .await
                .expect("wait for MCP shutdown");
        });
        let client = ().serve(client_transport).await.expect("initialize MCP client");

        let tools = client.list_all_tools().await.expect("list MCP tools");
        assert_eq!(tools.len(), 22);
        let render = tools
            .iter()
            .find(|tool| tool.name == "kamafeu_render")
            .expect("render tool is advertised");
        assert_eq!(
            render.input_schema["required"],
            json!(["voicebank", "input", "output"])
        );
        assert_eq!(
            render
                .annotations
                .as_ref()
                .and_then(|ann| ann.read_only_hint),
            Some(false)
        );
        assert_eq!(
            render
                .annotations
                .as_ref()
                .and_then(|ann| ann.destructive_hint),
            Some(true)
        );

        let ext_list = tools
            .iter()
            .find(|tool| tool.name == "kamafeu_extensions_list")
            .expect("extensions_list tool is advertised");
        assert_eq!(
            ext_list
                .annotations
                .as_ref()
                .and_then(|ann| ann.read_only_hint),
            Some(true)
        );
        let ext_invoke = tools
            .iter()
            .find(|tool| tool.name == "kamafeu_extensions_invoke")
            .expect("extensions_invoke tool is advertised");
        assert_eq!(
            ext_invoke
                .annotations
                .as_ref()
                .and_then(|ann| ann.read_only_hint),
            Some(false)
        );

        let directory = tempfile::tempdir().expect("MCP test directory");
        let output = directory.path().join("mcp-created.aps");
        let arguments = json!({
            "output": output,
            "name": "MCP project",
            "bpm": 123.0
        })
        .as_object()
        .expect("arguments object")
        .clone();
        let result = client
            .call_tool(
                CallToolRequestParams::new("kamafeu_create_project").with_arguments(arguments),
            )
            .await
            .expect("create APS project through MCP");
        assert_eq!(result.is_error, Some(false));
        assert!(output.exists());

        client.cancel().await.expect("close MCP client");
        server_task.await.expect("MCP server task");
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    #[tokio::test]
    async fn mcp_workspace_root_confines_reads_and_writes() {
        use rmcp::{model::CallToolRequestParams, ServiceExt};

        let outer = tempfile::tempdir().expect("outer directory");
        let workspace = outer.path().join("workspace");
        fs::create_dir_all(&workspace).expect("workspace directory");
        let outside_file = outer.path().join("outside.aps");

        let (server_transport, client_transport) = tokio::io::duplex(64 * 1024);
        let server_workspace = workspace.clone();
        let server_task = tokio::spawn(async move {
            KamafeuMcpServer::with_workspace_root(Some(server_workspace))
                .serve(server_transport)
                .await
                .expect("start confined MCP server")
                .waiting()
                .await
                .expect("wait for MCP shutdown");
        });
        let client = ().serve(client_transport).await.expect("initialize MCP client");

        // Relative path inside workspace succeeds.
        let ok_args = json!({
            "output": "inside.aps",
            "name": "Confined"
        })
        .as_object()
        .unwrap()
        .clone();
        let ok_res = client
            .call_tool(CallToolRequestParams::new("kamafeu_create_project").with_arguments(ok_args))
            .await
            .expect("create inside workspace");
        assert_eq!(ok_res.is_error, Some(false));
        assert!(workspace.join("inside.aps").exists());

        // Absolute path outside workspace is rejected.
        let escape_abs_args = json!({
            "output": outside_file
        })
        .as_object()
        .unwrap()
        .clone();
        let escape_abs_res = client
            .call_tool(
                CallToolRequestParams::new("kamafeu_create_project")
                    .with_arguments(escape_abs_args),
            )
            .await
            .expect("MCP call completes with error result");
        assert_eq!(escape_abs_res.is_error, Some(true));
        assert!(!outside_file.exists());

        // Parent traversal outside workspace is rejected.
        let escape_rel_args = json!({
            "output": "../escaped.aps"
        })
        .as_object()
        .unwrap()
        .clone();
        let escape_rel_res =
            execute_mcp_tool_with_root("create_project", escape_rel_args, Some(&workspace));
        assert_eq!(escape_rel_res.is_error, Some(true));
        assert!(!outer.path().join("escaped.aps").exists());

        // include_default on list_voicebanks is rejected when workspace root is active.
        let default_vb_args = json!({
            "include_default": true
        })
        .as_object()
        .unwrap()
        .clone();
        let default_vb_res =
            execute_mcp_tool_with_root("list_voicebanks", default_vb_args, Some(&workspace));
        assert_eq!(default_vb_res.is_error, Some(true));

        #[cfg(unix)]
        {
            let link_dir = workspace.join("escape_link");
            std::os::unix::fs::symlink(outer.path(), &link_dir).expect("symlink");
            let symlink_args = json!({
                "output": link_dir.join("via-symlink.aps")
            })
            .as_object()
            .unwrap()
            .clone();
            let symlink_res =
                execute_mcp_tool_with_root("create_project", symlink_args, Some(&workspace));
            assert_eq!(symlink_res.is_error, Some(true));
            assert!(!outer.path().join("via-symlink.aps").exists());

            // Broken symlink as intermediate ancestor must be rejected.
            let broken_dir_link = workspace.join("broken_escape");
            std::os::unix::fs::symlink(outer.path().join("does-not-exist"), &broken_dir_link)
                .expect("broken symlink");
            let broken_ancestor_args = json!({
                "output": "broken_escape/nested/via-broken.aps"
            })
            .as_object()
            .unwrap()
            .clone();
            let broken_ancestor_res = execute_mcp_tool_with_root(
                "create_project",
                broken_ancestor_args,
                Some(&workspace),
            );
            assert_eq!(broken_ancestor_res.is_error, Some(true));

            // Render provenance sidecar symlink pointing outside workspace must be rejected.
            let outside_sidecar = outer.path().join("pwned.json");
            let sidecar_link = workspace.join("out.wav.kamafeu.json");
            std::os::unix::fs::symlink(&outside_sidecar, &sidecar_link).expect("sidecar symlink");
            let render_args = json!({
                "voicebank": "vb",
                "input": "inside.aps",
                "output": "out.wav"
            })
            .as_object()
            .unwrap()
            .clone();
            let render_res = execute_mcp_tool_with_root("render", render_args, Some(&workspace));
            assert_eq!(render_res.is_error, Some(true));
            assert!(!outside_sidecar.exists());
        }

        client.cancel().await.expect("close MCP client");
        server_task.await.expect("MCP server task");
    }

    #[test]
    fn headless_render_writes_audio_inferred_from_output_extension() {
        let directory = tempfile::tempdir().expect("temporary render directory");
        let voicebank = directory.path().join("voicebank");
        fs::create_dir_all(&voicebank).expect("voicebank directory");
        let samples = (0..22_050)
            .map(|index| (index as f32 * std::f32::consts::TAU * 220.0 / 44_100.0).sin() * 0.2)
            .collect::<Vec<_>>();
        kamafeu::renderer::TrackRenderer::save_wav_samples(
            voicebank.join("source.wav"),
            &samples,
            44_100,
        )
        .expect("source WAV");
        fs::write(voicebank.join("oto.ini"), "source.wav=a,0,50,-450,40,10\n").expect("oto");

        let input = directory.path().join("project.aps");
        let output = directory.path().join("render.flac");
        let mut project = UProject {
            flags: "P86g-4Xcustom".to_string(),
            ..UProject::default()
        };
        project
            .extensions
            .push(kamafeu::project::model::UProjectExtension {
                id: "org.example.render-engine".to_string(),
                version: "2.0.0".to_string(),
                origin: "extensions/render-engine/kamafeu-extension.json".to_string(),
                manifest_fingerprint: "manifest-test".to_string(),
            });
        project.parts[0]
            .notes
            .push(UNote::new("a", "C4", 0.0, 350.0));
        save_project(&project, &input).expect("project");

        let summary = render_project_to_file(
            &voicebank,
            &input,
            &output,
            RenderOutputFormat::Auto,
            true,
            44_100,
            false,
            None,
            false,
        )
        .expect("render");
        assert_eq!(summary.format, AudioExportFormat::Flac16);
        assert!(summary.frame_count > 0);
        assert!(summary.diagnostics.is_safe());
        assert!(!summary.silent);
        assert_eq!(fs::read(&output).expect("FLAC")[..4], *b"fLaC");
        let provenance = fs::read_to_string(output.with_extension("flac.kamafeu.json"))
            .expect("render provenance");
        assert!(provenance.contains("P86g-4Xcustom"));
        assert!(provenance.contains("voicebank_wav"));
        assert!(provenance.contains("timing_diagnostics"));
        let provenance_json: serde_json::Value =
            serde_json::from_str(&provenance).expect("provenance JSON");
        let commands = provenance_json["commands"].as_array().expect("commands");
        assert!(commands.len() >= 2);
        assert!(commands.iter().all(serde_json::Value::is_string));
        assert!(
            provenance_json["cache_hits"].as_u64().unwrap_or(0)
                + provenance_json["cache_misses"].as_u64().unwrap_or(0)
                >= 1
        );
        assert!(provenance.contains("oto_preutter_ms"));
        assert!(provenance.contains("extension_details"));
        assert!(provenance.contains("org.example.render-engine"));
        assert!(provenance.contains("manifest-test"));
    }
}
