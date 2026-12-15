use std::io::{Error, ErrorKind};
use std::path::PathBuf;

use serde_json::{json, Value};

use kamafeu::{
    extensions::{
        built_in_capabilities, diagnose_project_extensions, diagnose_project_extensions_structured,
        discover, verify_wasm_extension_with_policy, DiscoveredExtension,
        ExtensionPermissionPolicy,
    },
    oto::{SingerScanner, Voicebank},
    project::model::UProject,
};

use super::{load_project, save_project};

pub(crate) fn voicebank_catalog_json(
    mut directories: Vec<PathBuf>,
    include_default: bool,
) -> Value {
    if directories.is_empty() || include_default {
        for directory in SingerScanner::default_singers_directories() {
            if !directories.contains(&directory) {
                directories.push(directory);
            }
        }
    }

    let voicebanks = SingerScanner::scan_directories(&directories)
        .into_iter()
        .map(|singer| {
            json!({
                "name": singer.name,
                "author": singer.author,
                "voice_type": singer.voice_type,
                "path": singer.path,
                "website": singer.web,
                "image_path": singer.image_path,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "directories": directories,
        "count": voicebanks.len(),
        "voicebanks": voicebanks,
    })
}

pub(crate) fn cache_info_json() -> Value {
    let directory = kamafeu::renderer::resampler_cache::persistent_cache_dir();
    let (disk_file_count, disk_bytes) = kamafeu::renderer::resampler_cache::get_disk_cache_stats();
    let (memory_entries, memory_samples) =
        kamafeu::renderer::resampler_cache::get_memory_cache_stats();
    let stats = kamafeu::renderer::resampler_cache::cache_stats();
    json!({
        "directory": directory,
        "disk_file_count": disk_file_count,
        "disk_bytes": disk_bytes,
        "memory_entries": memory_entries,
        "memory_samples": memory_samples,
        "hits": stats.hits,
        "misses": stats.misses,
        "renders": stats.renders,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConversionFingerprint {
    pub(crate) bpm: f64,
    pub(crate) time_signature_numerator: u8,
    pub(crate) time_signature_denominator: u8,
    pub(crate) track_count: usize,
    pub(crate) voice_part_count: usize,
    pub(crate) wave_part_count: usize,
    pub(crate) marker_count: usize,
    pub(crate) section_count: usize,
    pub(crate) extension_count: usize,
    pub(crate) note_count: usize,
    pub(crate) duration_ms: f64,
    pub(crate) pitch_bend_point_count: usize,
    pub(crate) dynamics_curve_point_count: usize,
    pub(crate) phoneme_override_count: usize,
    pub(crate) non_default_expression_count: usize,
    pub(crate) note_content_signature: u64,
}

impl ConversionFingerprint {
    pub(crate) fn from_project(project: &UProject) -> Self {
        let mut fingerprint = Self {
            bpm: project.bpm,
            time_signature_numerator: project.time_signature_numerator,
            time_signature_denominator: project.time_signature_denominator,
            track_count: project.tracks.len(),
            voice_part_count: project.parts.len(),
            wave_part_count: project.wave_parts.len(),
            marker_count: project.markers.len(),
            section_count: project.sections.len(),
            extension_count: project.extensions.len(),
            note_count: 0,
            duration_ms: 0.0,
            pitch_bend_point_count: 0,
            dynamics_curve_point_count: 0,
            phoneme_override_count: 0,
            non_default_expression_count: 0,
            note_content_signature: 0xcbf2_9ce4_8422_2325,
        };
        for part in &project.parts {
            fingerprint.hash_u64(part.track_index as u64);
            fingerprint.hash_f64(part.position_ms);
            for note in &part.notes {
                fingerprint.note_count += 1;
                fingerprint.duration_ms = fingerprint
                    .duration_ms
                    .max(part.position_ms + note.position_ms + note.duration_ms.max(0.0));
                fingerprint.pitch_bend_point_count += note.pitch_bend.points.len();
                fingerprint.dynamics_curve_point_count += note.expressions.dynamics_curve.len();
                fingerprint.phoneme_override_count += note.phoneme_overrides.len();
                if note.expressions != kamafeu::project::UExpressions::default() {
                    fingerprint.non_default_expression_count += 1;
                }
                fingerprint.hash_text(&note.lyric);
                fingerprint.hash_text(&note.pitch);
                fingerprint.hash_f64(note.position_ms);
                fingerprint.hash_f64(note.duration_ms);
                for phoneme_override in &note.phoneme_overrides {
                    fingerprint
                        .hash_text(&serde_json::to_string(phoneme_override).unwrap_or_default());
                }
            }
        }
        for wave in &project.wave_parts {
            fingerprint.duration_ms = fingerprint
                .duration_ms
                .max(wave.position_ms + wave.duration_ms.max(0.0));
        }
        fingerprint
    }

    fn hash_u64(&mut self, value: u64) {
        for byte in value.to_le_bytes() {
            self.note_content_signature ^= u64::from(byte);
            self.note_content_signature =
                self.note_content_signature.wrapping_mul(0x1000_0000_01b3);
        }
    }

    fn hash_f64(&mut self, value: f64) {
        self.hash_u64(value.to_bits());
    }

    fn hash_text(&mut self, value: &str) {
        self.hash_u64(value.len() as u64);
        for byte in value.as_bytes() {
            self.note_content_signature ^= u64::from(*byte);
            self.note_content_signature =
                self.note_content_signature.wrapping_mul(0x1000_0000_01b3);
        }
    }

    pub(crate) fn json(&self) -> Value {
        json!({
            "bpm": self.bpm,
            "time_signature": format!("{}/{}", self.time_signature_numerator, self.time_signature_denominator),
            "track_count": self.track_count,
            "voice_part_count": self.voice_part_count,
            "wave_part_count": self.wave_part_count,
            "marker_count": self.marker_count,
            "section_count": self.section_count,
            "extension_count": self.extension_count,
            "note_count": self.note_count,
            "duration_ms": self.duration_ms,
            "pitch_bend_point_count": self.pitch_bend_point_count,
            "dynamics_curve_point_count": self.dynamics_curve_point_count,
            "phoneme_override_count": self.phoneme_override_count,
            "non_default_expression_count": self.non_default_expression_count,
            "note_content_signature": format!("{:016x}", self.note_content_signature),
        })
    }
}

pub(crate) fn convert_project(
    input: &PathBuf,
    output: &PathBuf,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut source = load_project(input)?;
    source.normalize();
    let before = ConversionFingerprint::from_project(&source);
    save_project(&source, output)?;

    // Reopen through the selected adapter. A write succeeding is not enough:
    // interchange formats can intentionally omit data the native project has.
    let destination = load_project(output)?;
    let after = ConversionFingerprint::from_project(&destination);
    let mut warnings = Vec::new();
    compare_conversion_feature(
        &mut warnings,
        "tempo (BPM)",
        before.bpm,
        after.bpm,
        |left, right| (left - right).abs() > 0.001,
    );
    let before_meter = format!(
        "{}/{}",
        before.time_signature_numerator, before.time_signature_denominator
    );
    let after_meter = format!(
        "{}/{}",
        after.time_signature_numerator, after.time_signature_denominator
    );
    compare_conversion_feature(
        &mut warnings,
        "compasso",
        before_meter.as_str(),
        after_meter.as_str(),
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "faixas",
        before.track_count,
        after.track_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "partes vocais",
        before.voice_part_count,
        after.voice_part_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "partes de áudio",
        before.wave_part_count,
        after.wave_part_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "marcadores de projeto",
        before.marker_count,
        after.marker_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "seções de projeto",
        before.section_count,
        after.section_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "notas",
        before.note_count,
        after.note_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "conteúdo de letra, altura ou tempo das notas (assinatura)",
        before.note_content_signature,
        after.note_content_signature,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "duração do projeto (ms)",
        before.duration_ms,
        after.duration_ms,
        |left, right| (left - right).abs() > 1.0,
    );
    compare_conversion_feature(
        &mut warnings,
        "pontos de pitch bend",
        before.pitch_bend_point_count,
        after.pitch_bend_point_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "pontos de curva de dinâmica",
        before.dynamics_curve_point_count,
        after.dynamics_curve_point_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "overrides persistidos por fonema",
        before.phoneme_override_count,
        after.phoneme_override_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "notas com expressões não padrão",
        before.non_default_expression_count,
        after.non_default_expression_count,
        |left, right| left != right,
    );
    compare_conversion_feature(
        &mut warnings,
        "extensões associadas ao projeto",
        before.extension_count,
        after.extension_count,
        |left, right| left != right,
    );

    Ok(json!({
        "input": input,
        "output": output,
        "source": before.json(),
        "destination": after.json(),
        "warnings": warnings,
        "tracked_features_preserved": warnings.is_empty(),
    }))
}

fn compare_conversion_feature<T: std::fmt::Display + Copy>(
    warnings: &mut Vec<String>,
    label: &str,
    source: T,
    destination: T,
    differs: impl FnOnce(T, T) -> bool,
) {
    if differs(source, destination) {
        warnings.push(format!(
            "{label}: origem {source}, destino {destination}; revise este recurso após a conversão"
        ));
    }
}

pub(crate) fn project_validation_json(
    path: &PathBuf,
    extensions_path: Option<&PathBuf>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let project = load_project(path)?;
    let report = project.diagnostic_report();
    let extension_diagnostics = extensions_path
        .map(|catalog_path| {
            let discovery = discover(catalog_path);
            let mut diagnostics = diagnose_project_extensions(&project.extensions, &discovery);
            diagnostics.extend(discovery.diagnostics);
            diagnostics
        })
        .unwrap_or_default();
    Ok(json!({
        "path": path,
        "valid": report.is_valid(),
        "track_count": report.track_count,
        "voice_part_count": report.voice_part_count,
        "wave_part_count": report.wave_part_count,
        "note_count": report.note_count,
        "error_count": report.error_count(),
        "warning_count": report.warning_count(),
        "vocal_health_score": report.vocal_health_score(),
        "extension_diagnostics": extension_diagnostics,
        "extension_diagnostic_records": extensions_path.map(|catalog_path| {
            let discovery = discover(catalog_path);
            let mut records = diagnose_project_extensions_structured(&project.extensions, &discovery)
                .into_iter()
                .map(|record| serde_json::to_value(record).unwrap_or_else(|_| serde_json::json!({})))
                .collect::<Vec<_>>();
            records.extend(discovery.diagnostic_records.into_iter().map(|diagnostic| {
                serde_json::json!({
                    "extension_id": serde_json::Value::Null,
                    "kind": "discovery",
                    "detail": diagnostic.reason,
                    "manifest_path": diagnostic.manifest_path,
                })
            }));
            serde_json::to_value(records).unwrap_or_else(|_| serde_json::json!([]))
        }).unwrap_or_else(|| serde_json::json!([])),
        "issues": report.issues.iter().map(|issue| json!({
            "severity": format!("{:?}", issue.severity).to_ascii_lowercase(),
            "kind": format!("{:?}", issue.kind),
            "location": issue.location,
            "detail": issue.detail,
            "suggestion": issue.suggestion(),
        })).collect::<Vec<_>>(),
    }))
}

pub(crate) fn project_info_json(path: &PathBuf) -> Result<Value, Box<dyn std::error::Error>> {
    let project = load_project(path)?;
    let note_count: usize = project.parts.iter().map(|part| part.notes.len()).sum();
    let duration_ms = project
        .parts
        .iter()
        .flat_map(|part| {
            part.notes
                .iter()
                .map(move |note| part.position_ms + note.position_ms + note.duration_ms.max(0.0))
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
            json!({
                "index": index,
                "name": track.name,
                "note_count": track_notes,
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "path": path,
        "name": project.name,
        "bpm": project.bpm,
        "time_signature": format!("{}/{}", project.time_signature_numerator, project.time_signature_denominator),
        "track_count": project.tracks.len(),
        "voice_part_count": project.parts.len(),
        "wave_part_count": project.wave_parts.len(),
        "marker_count": project.markers.len(),
        "section_count": project.sections.len(),
        "sections": project.sections.iter().enumerate().map(|(index, section)| json!({
            "index": index,
            "name": section.name,
            "start_ms": section.start_ms,
            "end_ms": section.end_ms,
            "color": section.color,
        })).collect::<Vec<_>>(),
        "markers": project.markers.iter().enumerate().map(|(index, marker)| json!({
            "index": index,
            "name": marker.name,
            "position_ms": marker.position_ms,
            "color": marker.color,
        })).collect::<Vec<_>>(),
        "note_count": note_count,
        "duration_ms": duration_ms,
        "tracks": tracks,
    }))
}

pub(crate) fn voicebank_validation_json(
    path: &PathBuf,
) -> Result<Value, Box<dyn std::error::Error>> {
    let vb = Voicebank::new(path)?;
    let report = vb.diagnostic_report();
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
    Ok(json!({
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
    }))
}

pub(crate) fn extension_catalog_json(
    path: &PathBuf,
    verify_wasm: bool,
    grant_permissions: &[String],
    format_filter: Option<&str>,
    phonemizer_filter: Option<&str>,
) -> Value {
    let discovery = discover(path);
    let built_ins = built_in_capabilities();
    let policy = permission_policy(grant_permissions.to_vec());
    let matches_filter = |extension: &&DiscoveredExtension| {
        format_filter.is_none_or(|value| extension.manifest.formats.contains(value))
            && phonemizer_filter.is_none_or(|value| extension.manifest.phonemizers.contains(value))
    };
    let filtered_extensions = discovery
        .extensions
        .iter()
        .filter(matches_filter)
        .cloned()
        .collect::<Vec<_>>();
    json!({
        "path": path,
        "format_filter": format_filter,
        "phonemizer_filter": phonemizer_filter,
        "built_in_capabilities": built_ins.iter().map(|capability| json!({
            "id": capability.id,
            "name": capability.name,
            "kind": capability.kind,
            "description": capability.description,
        })).collect::<Vec<_>>(),
        "extensions": filtered_extensions.iter().map(|extension| json!({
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
        "wasm_verification": verify_wasm.then(|| wasm_verification_json(&filtered_extensions, &policy)),
    })
}

pub(crate) fn invoke_extension_json(
    path: &std::path::Path,
    id: &str,
    export_name: &str,
    argument: i32,
    bytes: bool,
    granted_permissions: &[String],
    parameters: &serde_json::Map<String, Value>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let discovery = discover(path);
    let extension = discovery
        .extensions
        .iter()
        .find(|extension| extension.manifest.id == id)
        .ok_or_else(|| {
            Error::new(
                ErrorKind::NotFound,
                format!("extensão não encontrada: {id}"),
            )
        })?;
    let policy = permission_policy(granted_permissions.to_vec());
    if bytes {
        let output = kamafeu::extensions::invoke_wasm_bytes(
            extension,
            &policy,
            export_name,
            argument,
            parameters,
        )
        .map_err(Error::other)?;
        Ok(json!({
            "id": id,
            "export": export_name,
            "argument": argument,
            "bytes_length": output.len(),
            "utf8": String::from_utf8_lossy(&output),
            "hex": output.iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
        }))
    } else {
        let output = kamafeu::extensions::invoke_wasm_i32_with_parameters(
            extension,
            &policy,
            export_name,
            argument,
            parameters,
        )
        .map_err(Error::other)?;
        Ok(json!({
            "id": id,
            "export": export_name,
            "argument": argument,
            "result": output,
        }))
    }
}

pub(crate) fn extension_entrypoint_status(extension: &DiscoveredExtension) -> &'static str {
    let Some(entrypoint) = extension.manifest.entrypoint.as_deref() else {
        return "not_declared";
    };
    if !entrypoint.to_ascii_lowercase().ends_with(".wasm") {
        return "not_wasm";
    }
    let Some(root) = extension.manifest_path.parent() else {
        return "missing";
    };
    if root.join(entrypoint).is_file() {
        "available"
    } else {
        "missing"
    }
}

pub(crate) fn permission_policy(granted: Vec<String>) -> ExtensionPermissionPolicy {
    ExtensionPermissionPolicy {
        granted: granted.into_iter().collect(),
    }
}

pub(crate) fn parse_extension_parameters(
    values: &[String],
) -> Result<serde_json::Map<String, serde_json::Value>, Box<dyn std::error::Error>> {
    let mut parameters = serde_json::Map::new();
    for value in values {
        let (name, raw) = value.split_once('=').ok_or_else(|| {
            Error::new(
                ErrorKind::InvalidInput,
                format!("parâmetro de extensão inválido '{value}'; use chave=valor JSON"),
            )
        })?;
        if name.trim().is_empty() {
            return Err(Error::new(ErrorKind::InvalidInput, "nome de parâmetro vazio").into());
        }
        let parsed = serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()));
        if parameters.insert(name.to_string(), parsed).is_some() {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                format!("parâmetro de extensão duplicado: '{name}'"),
            )
            .into());
        }
    }
    Ok(parameters)
}

pub(crate) fn wasm_verification_json(
    extensions: &[DiscoveredExtension],
    policy: &ExtensionPermissionPolicy,
) -> Vec<Value> {
    extensions
        .iter()
        .filter(|extension| {
            extension
                .manifest
                .entrypoint
                .as_deref()
                .is_some_and(|entrypoint| entrypoint.to_ascii_lowercase().ends_with(".wasm"))
        })
        .map(
            |extension| match verify_wasm_extension_with_policy(extension, policy) {
                Ok(info) => json!({
                    "id": info.id,
                    "ok": true,
                    "entrypoint": info.entrypoint,
                    "api_version": info.api_version,
                }),
                Err(error) => json!({ "id": extension.manifest.id, "ok": false, "error": error }),
            },
        )
        .collect()
}
