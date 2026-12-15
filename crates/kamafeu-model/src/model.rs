use crate::diffsinger_types::{DiffSingerPhonemizer, ExecutionProvider};
use crate::envelope::UtauEnvelope;
use crate::fx_settings::FxRackConfig;
use crate::phonemizer_mode::PhonemizerMode;
use crate::pitch::{midi_to_note_name, note_name_to_midi, VibratoParam};
use crate::shared::SharedVec;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_PROJECT_REVISION: AtomicU64 = AtomicU64::new(1);

fn allocate_project_revision() -> u64 {
    NEXT_PROJECT_REVISION.fetch_add(1, Ordering::Relaxed)
}

/// Controls how explicit phonetic data from an imported project is treated.
/// Preserve is intentionally the compatibility default: imported aliases are
/// authored data, not a hint to silently rewrite the whole phrase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportedPhonemePolicy {
    Preserve,
    Recalculate,
}

impl Default for ImportedPhonemePolicy {
    fn default() -> Self {
        Self::Preserve
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UPitchBendPoint {
    pub time_offset_ms: f64,
    pub pitch_offset_cents: f64,
    pub shape: String, // "", "s" (linear), "j" (exp), "r" (log)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UExpressionPoint {
    pub time_offset_ms: f64,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UPitchBend {
    pub points: SharedVec<UPitchBendPoint>,
    pub snap_first: bool,
    pub portamento_start_ms: f64,
    pub portamento_length_ms: f64,
    pub portamento_shape: String,
}

impl Default for UPitchBend {
    fn default() -> Self {
        Self {
            points: SharedVec::new(),
            snap_first: true,
            portamento_start_ms: -40.0,
            portamento_length_ms: 80.0,
            portamento_shape: "io".to_string(),
        }
    }
}

impl UPitchBend {
    /// Materializes the default portamento so newly created notes and adjacent
    /// notes behave identically in the editor, renderer and exported formats.
    pub fn ensure_portamento(
        &mut self,
        previous_midi: Option<u8>,
        current_midi: u8,
        adjacent: bool,
    ) {
        if self.points.is_empty() {
            let start = self.portamento_start_ms.clamp(-2000.0, 2000.0);
            let length = self.portamento_length_ms.clamp(1.0, 2000.0);
            let first_offset = if self.snap_first && adjacent {
                previous_midi
                    .map(|previous| (f64::from(previous) - f64::from(current_midi)) * 100.0)
                    .unwrap_or(0.0)
            } else {
                0.0
            };
            self.points = SharedVec::from(vec![
                UPitchBendPoint {
                    time_offset_ms: start,
                    pitch_offset_cents: first_offset,
                    shape: self.portamento_shape.clone(),
                },
                UPitchBendPoint {
                    time_offset_ms: start + length,
                    pitch_offset_cents: 0.0,
                    shape: self.portamento_shape.clone(),
                },
            ]);
        }
    }

    pub fn effective_points(
        &self,
        previous_midi: Option<u8>,
        current_midi: u8,
        adjacent: bool,
    ) -> Vec<UPitchBendPoint> {
        let start = self.portamento_start_ms.clamp(-2000.0, 2000.0);
        let length = self.portamento_length_ms.clamp(1.0, 2000.0);
        let automatic_portamento = || {
            vec![
                UPitchBendPoint {
                    time_offset_ms: start,
                    pitch_offset_cents: 0.0,
                    shape: self.portamento_shape.clone(),
                },
                UPitchBendPoint {
                    time_offset_ms: start + length,
                    pitch_offset_cents: 0.0,
                    shape: self.portamento_shape.clone(),
                },
            ]
        };

        if self.points.is_empty() {
            let mut points = automatic_portamento();
            if self.snap_first && adjacent {
                if let (Some(previous), Some(first)) = (previous_midi, points.first_mut()) {
                    first.pitch_offset_cents =
                        (f64::from(previous) - f64::from(current_midi)) * 100.0;
                }
            }
            points
        } else {
            let mut points = self.points.as_slice().to_vec();
            points.sort_by(|left, right| {
                left.time_offset_ms
                    .partial_cmp(&right.time_offset_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            if self.snap_first
                && adjacent
                && points
                    .first()
                    .is_some_and(|first| first.time_offset_ms > 0.0)
            {
                let mut auto = automatic_portamento();
                if let (Some(previous), Some(first)) = (previous_midi, auto.first_mut()) {
                    first.pitch_offset_cents =
                        (f64::from(previous) - f64::from(current_midi)) * 100.0;
                }
                points.extend(auto);
                points.sort_by(|left, right| {
                    left.time_offset_ms
                        .partial_cmp(&right.time_offset_ms)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            } else if self.snap_first && adjacent {
                if let (Some(previous), Some(first)) = (previous_midi, points.first_mut()) {
                    first.pitch_offset_cents =
                        (f64::from(previous) - f64::from(current_midi)) * 100.0;
                }
            }
            points
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UExpressions {
    pub dynamics: f64, // DYN (-240 to +120, in 0.1 dB units)
    #[serde(default)]
    pub dynamics_curve: Vec<UExpressionPoint>,
    pub pitch_delta: f64, // PITD (-1200 to +1200 cents, default 0)
    pub gender: f64,      // GEN (-100 to +100, default 0)
    #[serde(default = "default_velocity")]
    pub velocity: f64, // VEL (0 to 200, default 100)
    pub breathiness: f64, // BRE (-100 to +100, default 0)
    #[serde(default = "default_consonant_velocity")]
    pub consonant_velocity: f64, // (0 to 200, default 100)
    #[serde(default = "default_modulation")]
    pub modulation: f64, // MOD (0 to 200, default 0)
    #[serde(default = "default_expression_percent")]
    pub volume: f64, // VOL (0 to 200, default 100)
    #[serde(default = "default_expression_percent")]
    pub attack: f64, // ATK (0 to 200, default 100)
    #[serde(default)]
    pub decay: f64, // DEC (0 to 100, default 0)
    #[serde(default)]
    pub consonant_timing_offset_ms: f64, // Negative extends the consonant; positive shortens it (-500ms to +500ms)
    #[serde(default)]
    pub preutter_offset_ms: f64, // Pré-emissão / Início de transição timing shift (-500ms to +500ms)
    #[serde(default)]
    pub overlap_offset_ms: f64, // Overlap / Crossfade timing shift (-500ms to +500ms)
    /// OpenUtau per-phoneme attack-handle delta. This is timing, not ATK.
    #[serde(default)]
    pub attack_time_delta_ms: f64,
    /// OpenUtau per-phoneme release-handle delta. This is timing, not DEC.
    #[serde(default)]
    pub release_time_delta_ms: f64,
    /// Presamp marks this consonant as incompatible with VC/CV crossfading.
    /// It is an internal phonemizer decision, not an UTAU resampler flag.
    #[serde(default)]
    pub presamp_no_crossfade: bool,
    /// OpenUtau's per-phoneme NORM expression. `None` preserves the
    /// renderer's native behavior; Presamp may set it for generated pre-C
    /// consonants through `[CFLAGS]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presamp_normalization: Option<f64>,
    /// Absolute legacy UST values. Kept separate from editable deltas so an
    /// imported project reproduces its original timing against any oto.ini entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preutter_override_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlap_override_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_point_ms: Option<f64>,
    /// Per-note vowel F1 formant warp ratio (0.5 to 2.0, neutral 1.0).
    #[serde(default = "default_ratio_one", skip_serializing_if = "is_ratio_one")]
    pub f1_ratio: f64,
    /// Per-note vowel F2 formant warp ratio (0.5 to 2.0, neutral 1.0).
    #[serde(default = "default_ratio_one", skip_serializing_if = "is_ratio_one")]
    pub f2_ratio: f64,
    /// Per-note vowel F3 formant warp ratio (0.5 to 2.0, neutral 1.0; < 0.85 produces English retroflex R 'er').
    #[serde(default = "default_ratio_one", skip_serializing_if = "is_ratio_one")]
    pub f3_ratio: f64,
    /// Per-note acoustic vowel nasality (0.0 to 1.0, neutral 0.0).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub nasality: f64,
    /// Per-note Singer's Formant (~3 kHz presence/ring, -1.0 to 1.0, neutral 0.0).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub singers_formant: f64,
    /// Per-note vocal growl / rasp depth (0 to 100, default 0).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub growl: f64,
    /// Growl type: 0 = Subharmonic Rattle, 1 = Throat Rasp, 2 = Vocal Fry.
    #[serde(default)]
    pub growl_type: u8,
    /// Optional continuous curve for vocal growl / rasp.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub growl_curve: Vec<UExpressionPoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VowelFormantParams {
    pub f1_ratio: f64,
    pub f2_ratio: f64,
    pub f3_ratio: f64,
    pub nasality: f64,
    pub singers_formant: f64,
}

impl Default for VowelFormantParams {
    fn default() -> Self {
        Self {
            f1_ratio: 1.0,
            f2_ratio: 1.0,
            f3_ratio: 1.0,
            nasality: 0.0,
            singers_formant: 0.0,
        }
    }
}

fn default_ratio_one() -> f64 {
    1.0
}

fn is_ratio_one(val: &f64) -> bool {
    (*val - 1.0).abs() <= 1e-6
}

fn is_zero_f64(val: &f64) -> bool {
    val.abs() <= 1e-6
}

impl UExpressions {
    /// Returns `Some(VowelFormantParams)` when any formant ratio or nasal/presence control is active.
    pub fn vowel_formant(&self) -> Option<VowelFormantParams> {
        let r1 = if self.f1_ratio.is_finite() {
            self.f1_ratio.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let r2 = if self.f2_ratio.is_finite() {
            self.f2_ratio.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let r3 = if self.f3_ratio.is_finite() {
            self.f3_ratio.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let nas = if self.nasality.is_finite() {
            self.nasality.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let sf = if self.singers_formant.is_finite() {
            self.singers_formant.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        if (r1 - 1.0).abs() > 1e-6
            || (r2 - 1.0).abs() > 1e-6
            || (r3 - 1.0).abs() > 1e-6
            || nas > 1e-6
            || sf.abs() > 1e-6
        {
            Some(VowelFormantParams {
                f1_ratio: r1,
                f2_ratio: r2,
                f3_ratio: r3,
                nasality: nas,
                singers_formant: sf,
            })
        } else {
            None
        }
    }
}

fn default_expression_percent() -> f64 {
    100.0
}

fn default_modulation() -> f64 {
    0.0
}
fn default_consonant_velocity() -> f64 {
    100.0
}

fn default_velocity() -> f64 {
    100.0
}

impl Default for UExpressions {
    fn default() -> Self {
        Self {
            dynamics: 0.0,
            dynamics_curve: Vec::new(),
            pitch_delta: 0.0,
            gender: 0.0,
            velocity: 100.0,
            breathiness: 0.0,
            consonant_velocity: 100.0,
            modulation: 0.0,
            volume: 100.0,
            attack: 100.0,
            decay: 0.0,
            consonant_timing_offset_ms: 0.0,
            preutter_offset_ms: 0.0,
            overlap_offset_ms: 0.0,
            attack_time_delta_ms: 0.0,
            release_time_delta_ms: 0.0,
            presamp_no_crossfade: false,
            presamp_normalization: None,
            preutter_override_ms: None,
            overlap_override_ms: None,
            start_point_ms: None,
            f1_ratio: 1.0,
            f2_ratio: 1.0,
            f3_ratio: 1.0,
            nasality: 0.0,
            singers_formant: 0.0,
            growl: 0.0,
            growl_type: 0,
            growl_curve: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct UPhonemeOverride {
    pub index: usize,
    /// Stable KFV 2 selection overrides. These are not aliases and do not
    /// affect classic oto.ini resolution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_unit_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_layer_id: Option<String>,
    /// OpenUtau alternate suffix used while resolving the phoneme alias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alternate: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phoneme: Option<String>,
    /// Literal UTAU flags scoped to this phoneme. Unknown tokens are retained.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flags: Option<String>,
    /// Offset from the position proposed by the phonemizer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preutter_delta_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlap_delta_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_time_delta_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_time_delta_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consonant_timing_offset_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decay: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breathiness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gender: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modulation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_delta: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dynamics: Option<f64>,
    /// Optional UTAU envelope replacing the note envelope for this phoneme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<UtauEnvelope>,
    /// Optional vibrato curve scoped to this phoneme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vibrato: Option<VibratoParam>,
    /// Optional pitch/portamento curve scoped to this phoneme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_bend: Option<UPitchBend>,
}

impl UPhonemeOverride {
    /// Repairs values from permissive imports without changing the override's
    /// presence semantics. `None` continues to mean inheritance.
    pub fn normalize(&mut self, note_duration_ms: f64) {
        if let Some(value) = &mut self.consonant_timing_offset_ms {
            *value = if value.is_finite() {
                value.clamp(-500.0, 500.0)
            } else {
                0.0
            };
        }
        for value in [
            &mut self.preutter_delta_ms,
            &mut self.overlap_delta_ms,
            &mut self.attack_time_delta_ms,
            &mut self.release_time_delta_ms,
        ] {
            if let Some(delta) = value {
                *delta = if delta.is_finite() {
                    delta.clamp(-2_000.0, 2_000.0)
                } else {
                    0.0
                };
            }
        }
        if let Some(envelope) = &mut self.envelope {
            envelope.normalize(note_duration_ms);
        }
        if let Some(vibrato) = &mut self.vibrato {
            vibrato.normalize();
        }
        if let Some(pitch_bend) = &mut self.pitch_bend {
            if !pitch_bend.portamento_start_ms.is_finite() {
                pitch_bend.portamento_start_ms = -40.0;
            }
            if !pitch_bend.portamento_length_ms.is_finite() {
                pitch_bend.portamento_length_ms = 80.0;
            }
            pitch_bend.portamento_start_ms = pitch_bend.portamento_start_ms.clamp(-2000.0, 2000.0);
            pitch_bend.portamento_length_ms = pitch_bend.portamento_length_ms.clamp(1.0, 2000.0);
            if pitch_bend.portamento_shape.trim().is_empty() {
                pitch_bend.portamento_shape = "io".to_string();
            }
            pitch_bend.points.retain(|point| {
                point.time_offset_ms.is_finite() && point.pitch_offset_cents.is_finite()
            });
            pitch_bend.points.sort_by(|left, right| {
                left.time_offset_ms
                    .partial_cmp(&right.time_offset_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UNote {
    /// Pitch source used for voicebank lookup; None keeps automatic selection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voicebank_pitch: Option<String>,
    /// None inherits the active voicebank timbre; Some("") selects its neutral bank.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timbre: Option<String>,
    pub lyric: String,
    /// Optional explicit phonetic hint, equivalent to OpenUtau's
    /// `phoneticHint`. When present, phonemizers must not reinterpret the
    /// visible lyric before resolving aliases.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phonetic_hint: Option<String>,
    pub pitch: String,
    #[serde(alias = "start_time_ms")]
    pub position_ms: f64,
    pub duration_ms: f64,
    #[serde(default)]
    pub envelope: UtauEnvelope,
    #[serde(default)]
    pub vibrato: VibratoParam,
    #[serde(default)]
    pub pitch_bend: UPitchBend,
    #[serde(default)]
    pub expressions: UExpressions,
    #[serde(default)]
    pub flags: String,
    /// Durações autoradas dos subfonemas de uma nota composta. Projetos
    /// antigos deixam este vetor vazio e continuam usando divisão igual.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phoneme_durations_ms: Vec<f64>,
    /// Per-phoneme positions and oto.ini deltas imported from USTX or authored in
    /// Kamafeu. These remain independent from the musical note duration.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phoneme_overrides: Vec<UPhonemeOverride>,
    /// Optional per-note phonemizer override. `None` uses the track/global mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phonemizer_override: Option<String>,
}

impl UNote {
    pub fn new(
        lyric: impl Into<String>,
        pitch: impl Into<String>,
        position_ms: f64,
        duration_ms: f64,
    ) -> Self {
        let lyric_str = lyric.into();
        let pitch_str = pitch.into();
        Self {
            lyric: lyric_str,
            phonetic_hint: None,
            voicebank_pitch: None,
            timbre: None,
            pitch: pitch_str,
            position_ms,
            duration_ms,
            envelope: UtauEnvelope::default(),
            vibrato: VibratoParam::default(),
            pitch_bend: UPitchBend::default(),
            expressions: UExpressions::default(),
            flags: String::new(),
            phoneme_durations_ms: Vec::new(),
            phoneme_overrides: Vec::new(),
            phonemizer_override: None,
        }
    }

    /// Restaura todos os parâmetros de expressão, envelopes UTAU, vibrato, curvas de afinação,
    /// flags e durações fonéticas da nota para seus valores padrão de fábrica.
    pub fn reset_all_parameters(&mut self) {
        self.voicebank_pitch = None;
        self.timbre = None;
        self.envelope = UtauEnvelope::default();
        self.vibrato = VibratoParam::default();
        self.pitch_bend = UPitchBend::default();
        self.expressions = UExpressions::default();
        self.flags.clear();
        self.phoneme_durations_ms.clear();
        self.phoneme_overrides.clear();
        self.phonemizer_override = None;
    }

    /// Resolve durações internas válidas para `count` fonemas, preservando as
    /// proporções autoradas quando a nota inteira foi redimensionada.
    pub fn resolved_phoneme_durations(&self, count: usize) -> Vec<f64> {
        if count == 0 {
            return Vec::new();
        }
        let total = self.duration_ms.max(0.0);
        let authored_sum: f64 = self.phoneme_durations_ms.iter().sum();
        if self.phoneme_durations_ms.len() == count
            && authored_sum.is_finite()
            && authored_sum > 0.0
            && self
                .phoneme_durations_ms
                .iter()
                .all(|duration| duration.is_finite() && *duration > 0.0)
        {
            let scale = total / authored_sum;
            return self
                .phoneme_durations_ms
                .iter()
                .map(|duration| duration * scale)
                .collect();
        }
        vec![total / count as f64; count]
    }

    /// Move uma fronteira entre dois subfonemas sem alterar a duração total
    /// nem as demais divisões.
    pub fn set_phoneme_boundary(&mut self, count: usize, boundary: usize, position_ms: f64) {
        if count < 2 || boundary == 0 || boundary >= count {
            return;
        }
        let mut durations = if self.phoneme_durations_ms.len() == count {
            self.phoneme_durations_ms.clone()
        } else {
            self.resolved_phoneme_durations(count)
        };
        let pair_start: f64 = durations[..boundary - 1].iter().sum();
        let pair_total = durations[boundary - 1] + durations[boundary];
        let minimum = 10.0f64.min(pair_total / 2.0);
        let left = (position_ms - pair_start).clamp(minimum, pair_total - minimum);
        durations[boundary - 1] = left;
        durations[boundary] = pair_total - left;
        self.phoneme_durations_ms = durations;
    }

    pub fn midi_key(&self) -> u8 {
        note_name_to_midi(&self.pitch)
            .or_else(|| self.pitch.parse::<u8>().ok())
            .unwrap_or(60)
    }

    pub fn set_midi_key(&mut self, key: u8) {
        self.pitch = midi_to_note_name(key);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UTrack {
    pub name: String,
    pub singer: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voicebank_path: Option<String>,
    /// DiffSinger language and speaker are track-local so legacy projects
    /// continue to use bank defaults when these fields are absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diffsinger_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diffsinger_speaker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diffsinger_phonemizer: Option<DiffSingerPhonemizer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diffsinger_provider: Option<ExecutionProvider>,
    /// Stable KFV 2 identity for this track. The legacy path above remains a
    /// location hint so older projects and imports remain readable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_voicebank: Option<NativeVoicebankReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phonemizer: Option<PhonemizerMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resampler: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wavtool: Option<String>,
    /// Flags inherited by notes on this track. Unknown UTAU flags are kept
    /// verbatim and merged by `EffectiveFlags` at render time.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub flags: String,
    pub volume_db: f64,
    pub pan: f64,
    pub mute: bool,
    pub solo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx_rack: Option<FxRackConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_rgb: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_group: Option<String>,
    #[serde(default, skip_serializing_if = "SharedVec::is_empty")]
    pub volume_automation: SharedVec<UExpressionPoint>,
    #[serde(default, skip_serializing_if = "SharedVec::is_empty")]
    pub pan_automation: SharedVec<UExpressionPoint>,
}

impl Default for UTrack {
    fn default() -> Self {
        Self {
            name: "Track 1".to_string(),
            singer: "Default Singer".to_string(),
            voicebank_path: None,
            diffsinger_language: None,
            diffsinger_speaker: None,
            diffsinger_phonemizer: None,
            diffsinger_provider: None,
            native_voicebank: None,
            phonemizer: None,
            resampler: None,
            wavtool: None,
            flags: String::new(),
            volume_db: 0.0,
            pan: 0.0,
            mute: false,
            solo: false,
            fx_rack: None,
            color_rgb: None,
            bus_group: None,
            volume_automation: SharedVec::new(),
            pan_automation: SharedVec::new(),
        }
    }
}

impl UTrack {
    pub fn volume_db_at_ms(&self, time_ms: f64) -> f64 {
        let delta = sample_linear_automation(&self.volume_automation, time_ms);
        (self.volume_db + delta).clamp(-60.0, 12.0)
    }

    pub fn pan_at_ms(&self, time_ms: f64) -> f64 {
        let delta = sample_linear_automation(&self.pan_automation, time_ms);
        (self.pan + delta).clamp(-1.0, 1.0)
    }
}

fn sample_linear_automation(points: &[UExpressionPoint], time_ms: f64) -> f64 {
    if points.is_empty() {
        return 0.0;
    }
    if points.len() == 1 || time_ms <= points[0].time_offset_ms {
        return points[0].value;
    }
    let last = &points[points.len() - 1];
    if time_ms >= last.time_offset_ms {
        return last.value;
    }
    for pair in points.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if time_ms >= a.time_offset_ms && time_ms <= b.time_offset_ms {
            let span = (b.time_offset_ms - a.time_offset_ms).max(1e-6);
            let t = ((time_ms - a.time_offset_ms) / span).clamp(0.0, 1.0);
            return a.value + (b.value - a.value) * t;
        }
    }
    0.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UTimbrePoint {
    pub time_offset_ms: f64,
    pub timbre: Option<String>,
    #[serde(default = "default_ratio_one")]
    pub weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UVoicePart {
    pub name: String,
    pub track_index: usize,
    pub position_ms: f64,
    #[serde(default)]
    pub duration_ms: f64,
    pub notes: SharedVec<UNote>,
    /// Continuous or stepped UTAU voice color automation points along the phrase.
    #[serde(default, skip_serializing_if = "SharedVec::is_empty")]
    pub timbre_curve: SharedVec<UTimbrePoint>,
}

impl UVoicePart {
    pub fn new(name: impl Into<String>, track_index: usize) -> Self {
        Self {
            name: name.into(),
            track_index,
            position_ms: 0.0,
            duration_ms: 0.0,
            notes: SharedVec::new(),
            timbre_curve: SharedVec::new(),
        }
    }

    /// Evaluates the active voice color / timbre from the automation line at a given absolute millisecond.
    pub fn timbre_at_ms(&self, time_ms: f64) -> Option<&str> {
        if self.timbre_curve.is_empty() {
            return None;
        }
        let rel_ms = time_ms - self.position_ms;
        self.timbre_curve
            .iter()
            .filter(|pt| pt.time_offset_ms <= rel_ms)
            .last()
            .and_then(|pt| pt.timbre.as_deref())
    }

    pub fn effective_duration_ms(&self) -> f64 {
        let notes_end = self
            .notes
            .iter()
            .map(|n| n.position_ms + n.duration_ms)
            .fold(0.0, f64::max);
        if self.duration_ms > 0.0 {
            self.duration_ms.max(notes_end).max(200.0)
        } else {
            notes_end.max(500.0)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UWavePart {
    pub name: String,
    pub file_path: String,
    pub track_index: usize,
    pub position_ms: f64,
    #[serde(default)]
    pub file_offset_ms: f64,
    #[serde(default)]
    pub volume_db: f64,
    #[serde(default)]
    pub duration_ms: f64,
}

impl UWavePart {
    pub fn new(name: impl Into<String>, file_path: impl Into<String>, track_index: usize) -> Self {
        Self::with_duration(name, file_path, track_index, 0.0)
    }

    pub fn with_duration(
        name: impl Into<String>,
        file_path: impl Into<String>,
        track_index: usize,
        duration_ms: f64,
    ) -> Self {
        Self {
            name: name.into(),
            file_path: file_path.into(),
            track_index,
            position_ms: 0.0,
            file_offset_ms: 0.0,
            volume_db: 0.0,
            duration_ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UProjectMarker {
    pub name: String,
    pub position_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

impl UProjectMarker {
    pub fn new(name: impl Into<String>, position_ms: f64) -> Self {
        Self {
            name: name.into(),
            position_ms,
            color: None,
        }
    }
}

/// A named span on the arrangement timeline, useful for verses, choruses and
/// review ranges. Sections deliberately remain independent from notes so they
/// survive editing, retiming and track changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UProjectSection {
    pub name: String,
    pub start_ms: f64,
    pub end_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// Persisted, non-musical state from the most recent progressive render.
/// Keeping this separate from notes means an interrupted preview can be
/// inspected or retried without changing the composition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UProjectRenderState {
    pub pipeline_fingerprint: String,
    pub chunks: Vec<UProjectRenderChunk>,
    pub scheduler_generation: u64,
    pub scheduler_state: String,
    pub scheduler_played_ms: f64,
    pub scheduler_queued_until_ms: f64,
    pub scheduler_last_event: String,
}

impl Default for UProjectRenderState {
    fn default() -> Self {
        Self {
            pipeline_fingerprint: String::new(),
            chunks: Vec::new(),
            scheduler_generation: 0,
            scheduler_state: "idle".to_string(),
            scheduler_played_ms: 0.0,
            scheduler_queued_until_ms: 0.0,
            scheduler_last_event: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UProjectRenderChunk {
    pub index: usize,
    pub start_ms: f64,
    pub end_ms: f64,
    pub is_final: bool,
    pub status: String,
    pub error: Option<String>,
}

impl Default for UProjectRenderChunk {
    fn default() -> Self {
        Self {
            index: 0,
            start_ms: 0.0,
            end_ms: 0.0,
            is_final: false,
            status: "unknown".to_string(),
            error: None,
        }
    }
}

impl UProjectSection {
    pub fn new(name: impl Into<String>, start_ms: f64, end_ms: f64) -> Self {
        Self {
            name: name.into(),
            start_ms,
            end_ms,
            color: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UProject {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_fx: Option<FxRackConfig>,
    /// Version of the native APS data contract. Missing in legacy projects.
    #[serde(default = "default_project_schema_version")]
    pub schema_version: u32,
    pub name: String,
    pub bpm: f64,
    #[serde(default = "default_time_signature_numerator")]
    pub time_signature_numerator: u8,
    #[serde(default = "default_time_signature_denominator")]
    pub time_signature_denominator: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voicebank: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voicebank_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phonemizer: Option<PhonemizerMode>,
    /// Import policy for explicit aliases/phoneme overrides. Optional in the
    /// serialized format so older projects keep the preserve behavior.
    #[serde(default, skip_serializing_if = "is_default_imported_phoneme_policy")]
    pub imported_phoneme_policy: ImportedPhonemePolicy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resampler: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wavtool: Option<String>,
    /// Project-level literal UTAU flags. More specific scopes override the
    /// same token while preserving tokens unknown to Kamafeu.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub flags: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_threads: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_state: Option<UProjectRenderState>,
    /// Extensions associated with this project. The host may keep entries
    /// visible even when they are currently unavailable or incompatible.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<UProjectExtension>,
    pub tracks: SharedVec<UTrack>,
    pub parts: SharedVec<UVoicePart>,
    #[serde(default, skip_serializing_if = "SharedVec::is_empty")]
    pub wave_parts: SharedVec<UWavePart>,
    #[serde(default, skip_serializing_if = "SharedVec::is_empty")]
    pub markers: SharedVec<UProjectMarker>,
    #[serde(default, skip_serializing_if = "SharedVec::is_empty")]
    pub sections: SharedVec<UProjectSection>,
    #[serde(default, skip_serializing_if = "SharedVec::is_empty")]
    pub annotations: SharedVec<UPianoRollAnnotation>,
    /// Lightweight monotonic revision identifier for fast change detection in
    /// undo/redo history. Excluded from serialization and `PartialEq`.
    #[serde(skip)]
    pub revision: u64,
}

impl PartialEq for UProject {
    fn eq(&self, other: &Self) -> bool {
        self.master_fx == other.master_fx
            && self.schema_version == other.schema_version
            && self.name == other.name
            && self.bpm == other.bpm
            && self.time_signature_numerator == other.time_signature_numerator
            && self.time_signature_denominator == other.time_signature_denominator
            && self.voicebank == other.voicebank
            && self.voicebank_path == other.voicebank_path
            && self.phonemizer == other.phonemizer
            && self.imported_phoneme_policy == other.imported_phoneme_policy
            && self.resampler == other.resampler
            && self.wavtool == other.wavtool
            && self.flags == other.flags
            && self.sample_rate == other.sample_rate
            && self.render_threads == other.render_threads
            && self.render_state == other.render_state
            && self.extensions == other.extensions
            && self.tracks == other.tracks
            && self.parts == other.parts
            && self.wave_parts == other.wave_parts
            && self.markers == other.markers
            && self.sections == other.sections
            && self.annotations == other.annotations
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UPianoRollAnnotation {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_index: Option<usize>,
    pub kind: AnnotationKind,
    #[serde(default)]
    pub created_at_ms: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AnnotationKind {
    Drawing {
        points: Vec<(f64, f64)>, // (time_ms, midi_pitch)
        color: [u8; 4],
        width: f32,
        #[serde(default)]
        is_highlighter: bool,
    },
    TextNote {
        time_ms: f64,
        midi_pitch: f64,
        text: String,
        color: [u8; 4],
        #[serde(default = "default_annotation_font_size")]
        font_size: f32,
        #[serde(default)]
        monospace: bool,
    },
    Geometry {
        start: (f64, f64),
        end: (f64, f64),
        color: [u8; 4],
        width: f32,
        shape: AnnotationShape,
        #[serde(default)]
        filled: bool,
    },
}

fn default_annotation_font_size() -> f32 {
    14.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AnnotationShape {
    #[default]
    Line,
    Rectangle,
    Ellipse,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UProjectExtension {
    pub id: String,
    pub version: String,
    pub origin: String,
    pub manifest_fingerprint: String,
}

/// Reproducibility metadata for a native voicebank bound to this project.
/// Stable IDs and hashes are authoritative; the source path is only a hint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeVoicebankReference {
    pub bank_id: String,
    pub bank_version: String,
    pub package_revision: u32,
    pub content_sha256: String,
    pub engine_id: String,
    pub engine_api_major: u32,
    pub planner_version: String,
    pub phonetic_profile_id: String,
    pub style_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_path_hint: Option<String>,
}

fn default_time_signature_numerator() -> u8 {
    4
}

pub const CURRENT_PROJECT_SCHEMA_VERSION: u32 = 4;

fn default_project_schema_version() -> u32 {
    CURRENT_PROJECT_SCHEMA_VERSION
}

fn default_time_signature_denominator() -> u8 {
    4
}

fn is_default_imported_phoneme_policy(policy: &ImportedPhonemePolicy) -> bool {
    *policy == ImportedPhonemePolicy::Preserve
}

impl Default for UProject {
    fn default() -> Self {
        Self {
            master_fx: None,
            schema_version: CURRENT_PROJECT_SCHEMA_VERSION,
            name: "Novo Projeto".to_string(),
            bpm: 120.0,
            time_signature_numerator: 4,
            time_signature_denominator: 4,
            voicebank: None,
            voicebank_path: None,
            phonemizer: None,
            imported_phoneme_policy: ImportedPhonemePolicy::Preserve,
            resampler: None,
            wavtool: None,
            flags: String::new(),
            sample_rate: None,
            render_threads: None,
            render_state: None,
            extensions: Vec::new(),
            tracks: SharedVec::from(vec![UTrack::default()]),
            parts: SharedVec::from(vec![UVoicePart::new("Parte Vocal 1", 0)]),
            wave_parts: SharedVec::new(),
            markers: SharedVec::new(),
            sections: SharedVec::new(),
            annotations: SharedVec::new(),
            revision: allocate_project_revision(),
        }
    }
}

impl UProject {
    /// Returns the lightweight monotonic revision counter for this project state.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Assigns a fresh monotonic revision ID to this project state and returns it.
    pub fn bump_revision(&mut self) -> u64 {
        self.revision = allocate_project_revision();
        self.revision
    }

    /// Returns `true` when all heavy `Arc`-backed collections point to the exact
    /// same allocations (O(1) pointer checks, zero element traversal).
    pub fn shares_heavy_collections(&self, other: &Self) -> bool {
        self.tracks.ptr_eq(&other.tracks)
            && self.parts.ptr_eq(&other.parts)
            && self.wave_parts.ptr_eq(&other.wave_parts)
            && self.markers.ptr_eq(&other.markers)
            && self.sections.ptr_eq(&other.sections)
            && self.annotations.ptr_eq(&other.annotations)
    }

    /// Compares only the lightweight non-collection metadata fields of `UProject`.
    pub fn scalar_metadata_eq(&self, other: &Self) -> bool {
        self.master_fx == other.master_fx
            && self.schema_version == other.schema_version
            && self.name == other.name
            && self.bpm == other.bpm
            && self.time_signature_numerator == other.time_signature_numerator
            && self.time_signature_denominator == other.time_signature_denominator
            && self.voicebank == other.voicebank
            && self.voicebank_path == other.voicebank_path
            && self.phonemizer == other.phonemizer
            && self.imported_phoneme_policy == other.imported_phoneme_policy
            && self.resampler == other.resampler
            && self.wavtool == other.wavtool
            && self.flags == other.flags
            && self.sample_rate == other.sample_rate
            && self.render_threads == other.render_threads
            && self.render_state == other.render_state
            && self.extensions == other.extensions
    }
    /// Drop imported phonetic decisions when the user explicitly requests a
    /// full recalculation. Musical timing, expressions and flags are kept.
    pub fn recalculate_imported_phonemes(&mut self) {
        for part in &mut self.parts {
            for note in &mut part.notes {
                note.phonetic_hint = None;
                note.phoneme_overrides.clear();
                note.phoneme_durations_ms.clear();
            }
        }
    }

    /// Change the project tempo while keeping every event on the same musical beat.
    ///
    /// Timeline values are stored in milliseconds, so changing only `bpm` would
    /// leave playback speed unchanged. Rescaling positions and durations by the
    /// inverse tempo ratio preserves their beat positions and makes the tempo
    /// change audible.
    pub fn set_bpm_preserving_beats(&mut self, new_bpm: f64) -> Option<f64> {
        if !new_bpm.is_finite() || new_bpm <= 0.0 {
            return None;
        }

        let old_bpm = if self.bpm.is_finite() && self.bpm > 0.0 {
            self.bpm
        } else {
            120.0
        };
        let new_bpm = new_bpm.clamp(20.0, 999.0);
        let time_scale = old_bpm / new_bpm;

        if (old_bpm - new_bpm).abs() <= f64::EPSILON {
            self.bpm = new_bpm;
            return Some(1.0);
        }

        for part in &mut self.parts {
            part.position_ms *= time_scale;
            for note in &mut part.notes {
                note.position_ms *= time_scale;
                note.duration_ms *= time_scale;
                for point in &mut note.pitch_bend.points {
                    point.time_offset_ms *= time_scale;
                }
            }
        }
        for wave in &mut self.wave_parts {
            wave.position_ms *= time_scale;
        }
        for track in &mut self.tracks {
            for pt in &mut track.volume_automation {
                pt.time_offset_ms *= time_scale;
            }
            for pt in &mut track.pan_automation {
                pt.time_offset_ms *= time_scale;
            }
        }
        for marker in &mut self.markers {
            marker.position_ms *= time_scale;
        }
        for section in &mut self.sections {
            section.start_ms *= time_scale;
            section.end_ms *= time_scale;
        }
        for annotation in &mut self.annotations {
            annotation.created_at_ms *= time_scale;
            match &mut annotation.kind {
                AnnotationKind::Drawing { points, .. } => {
                    for pt in points {
                        pt.0 *= time_scale;
                    }
                }
                AnnotationKind::TextNote { time_ms, .. } => {
                    *time_ms *= time_scale;
                }
                AnnotationKind::Geometry { start, end, .. } => {
                    start.0 *= time_scale;
                    end.0 *= time_scale;
                }
            }
        }

        self.bpm = new_bpm;
        Some(time_scale)
    }

    /// Restore invariants after loading permissive third-party project files.
    pub fn normalize(&mut self) {
        if self.schema_version == 0 {
            self.schema_version = CURRENT_PROJECT_SCHEMA_VERSION;
        }
        // Future documents may be opened read-only by older hosts. The APS
        // writer rejects them instead of silently downgrading their schema.
        if !self.bpm.is_finite() || self.bpm <= 0.0 {
            self.bpm = 120.0;
        }
        self.bpm = self.bpm.clamp(20.0, 999.0);
        self.time_signature_numerator = self.time_signature_numerator.clamp(1, 32);
        self.time_signature_denominator = match self.time_signature_denominator {
            1 | 2 | 4 | 8 | 16 | 32 => self.time_signature_denominator,
            _ => 4,
        };

        for extension in &mut self.extensions {
            extension.id = extension.id.trim().to_string();
            extension.version = extension.version.trim().to_string();
            extension.origin = extension.origin.trim().to_string();
            extension.manifest_fingerprint = extension.manifest_fingerprint.trim().to_string();
        }
        self.extensions.sort_by(|left, right| {
            left.id
                .cmp(&right.id)
                .then_with(|| left.version.cmp(&right.version))
                .then_with(|| left.origin.cmp(&right.origin))
                .then_with(|| left.manifest_fingerprint.cmp(&right.manifest_fingerprint))
        });
        self.extensions.dedup();

        let max_part_track = self
            .parts
            .iter()
            .map(|part| part.track_index.saturating_add(1))
            .max()
            .unwrap_or(1);
        let max_wave_track = self
            .wave_parts
            .iter()
            .map(|wave| wave.track_index.saturating_add(1))
            .max()
            .unwrap_or(1);
        let required_tracks = max_part_track.max(max_wave_track).max(1);

        while self.tracks.len() < required_tracks {
            self.tracks.push(UTrack {
                name: format!("Track {}", self.tracks.len() + 1),
                ..UTrack::default()
            });
        }
        if self.parts.is_empty() {
            self.parts.push(UVoicePart::new("Parte Vocal 1", 0));
        }

        for wave in &mut self.wave_parts {
            if !wave.position_ms.is_finite() {
                wave.position_ms = 0.0;
            }
            wave.position_ms = wave.position_ms.max(0.0);
            if !wave.volume_db.is_finite() {
                wave.volume_db = 0.0;
            }
            wave.volume_db = wave.volume_db.clamp(-60.0, 12.0);
        }

        for (index, marker) in self.markers.iter_mut().enumerate() {
            if !marker.position_ms.is_finite() {
                marker.position_ms = 0.0;
            }
            marker.position_ms = marker.position_ms.max(0.0);
            if marker.name.trim().is_empty() {
                marker.name = format!("Marcador {}", index + 1);
            }
            marker.name = marker.name.trim().chars().take(120).collect();
            marker.color = marker.color.take().filter(|color| {
                let color = color.trim();
                color.len() == 7
                    && color.starts_with('#')
                    && color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
            });
        }
        self.markers.sort_by(|left, right| {
            left.position_ms
                .partial_cmp(&right.position_ms)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| left.name.cmp(&right.name))
        });

        for (index, section) in self.sections.iter_mut().enumerate() {
            if !section.start_ms.is_finite() {
                section.start_ms = 0.0;
            }
            if !section.end_ms.is_finite() {
                section.end_ms = section.start_ms;
            }
            section.start_ms = section.start_ms.max(0.0);
            section.end_ms = section.end_ms.max(section.start_ms);
            if section.name.trim().is_empty() {
                section.name = format!("Seção {}", index + 1);
            }
            section.name = section.name.trim().chars().take(120).collect();
            section.color = section.color.take().filter(|color| {
                let color = color.trim();
                color.len() == 7
                    && color.starts_with('#')
                    && color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
            });
        }
        self.sections.sort_by(|left, right| {
            left.start_ms
                .partial_cmp(&right.start_ms)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| left.name.cmp(&right.name))
        });

        for track in &mut self.tracks {
            if !track.volume_db.is_finite() {
                track.volume_db = 0.0;
            }
            if !track.pan.is_finite() {
                track.pan = 0.0;
            }
            track.volume_db = track.volume_db.clamp(-60.0, 12.0);
            track.pan = track.pan.clamp(-1.0, 1.0);
            track.bus_group = track
                .bus_group
                .take()
                .map(|g| g.trim().to_string())
                .filter(|g| !g.is_empty());
            track
                .volume_automation
                .retain(|pt| pt.time_offset_ms.is_finite() && pt.value.is_finite());
            for pt in &mut track.volume_automation {
                pt.time_offset_ms = pt.time_offset_ms.max(0.0);
                pt.value = pt.value.clamp(-60.0, 12.0);
            }
            track.volume_automation.sort_by(|a, b| {
                a.time_offset_ms
                    .partial_cmp(&b.time_offset_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            track
                .pan_automation
                .retain(|pt| pt.time_offset_ms.is_finite() && pt.value.is_finite());
            for pt in &mut track.pan_automation {
                pt.time_offset_ms = pt.time_offset_ms.max(0.0);
                pt.value = pt.value.clamp(-1.0, 1.0);
            }
            track.pan_automation.sort_by(|a, b| {
                a.time_offset_ms
                    .partial_cmp(&b.time_offset_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }

        for part in &mut self.parts {
            if !part.position_ms.is_finite() {
                part.position_ms = 0.0;
            }
            part.position_ms = part.position_ms.max(0.0);
            for note in &mut part.notes {
                if !note.position_ms.is_finite() {
                    note.position_ms = 0.0;
                }
                if !note.duration_ms.is_finite() {
                    note.duration_ms = 1.0;
                }
                note.position_ms = note.position_ms.max(0.0);
                note.duration_ms = note.duration_ms.max(1.0);
                for phoneme_override in &mut note.phoneme_overrides {
                    phoneme_override.normalize(note.duration_ms);
                }
                note.envelope.normalize(note.duration_ms);
                if !note.envelope.crossfade_ms.is_finite() {
                    note.envelope.crossfade_ms = 0.0;
                }
                note.envelope.crossfade_ms = note.envelope.crossfade_ms.clamp(0.0, 500.0);
                note.envelope.p2 = if note.envelope.p2.is_finite() {
                    note.envelope.p2.clamp(0.0, 500.0)
                } else {
                    5.0
                };
                note.envelope.p5 = if note.envelope.p5.is_finite() {
                    note.envelope.p5.clamp(0.0, 500.0)
                } else {
                    35.0
                };
                if note
                    .phoneme_durations_ms
                    .iter()
                    .any(|duration| !duration.is_finite() || *duration <= 0.0)
                {
                    note.phoneme_durations_ms.clear();
                }
                if !note.expressions.consonant_velocity.is_finite() {
                    note.expressions.consonant_velocity = 100.0;
                }
                note.expressions.consonant_velocity =
                    note.expressions.consonant_velocity.clamp(-100.0, 200.0);
                if !note.expressions.velocity.is_finite() {
                    note.expressions.velocity = 100.0;
                }
                if !note.expressions.dynamics.is_finite() {
                    note.expressions.dynamics = 0.0;
                }
                if !note.expressions.pitch_delta.is_finite() {
                    note.expressions.pitch_delta = 0.0;
                }
                if !note.expressions.gender.is_finite() {
                    note.expressions.gender = 0.0;
                }
                if !note.expressions.breathiness.is_finite() {
                    note.expressions.breathiness = 0.0;
                }
                if !note.expressions.modulation.is_finite() {
                    note.expressions.modulation = 0.0;
                }
                if !note.expressions.volume.is_finite() {
                    note.expressions.volume = 100.0;
                }
                if !note.expressions.attack.is_finite() {
                    note.expressions.attack = 100.0;
                }
                if !note.expressions.decay.is_finite() {
                    note.expressions.decay = 0.0;
                }
                if !note.expressions.f1_ratio.is_finite() {
                    note.expressions.f1_ratio = 1.0;
                }
                if !note.expressions.f2_ratio.is_finite() {
                    note.expressions.f2_ratio = 1.0;
                }
                if !note.expressions.f3_ratio.is_finite() {
                    note.expressions.f3_ratio = 1.0;
                }
                if !note.expressions.nasality.is_finite() {
                    note.expressions.nasality = 0.0;
                }
                if !note.expressions.singers_formant.is_finite() {
                    note.expressions.singers_formant = 0.0;
                }
                note.expressions.f1_ratio = note.expressions.f1_ratio.clamp(0.5, 2.0);
                note.expressions.f2_ratio = note.expressions.f2_ratio.clamp(0.5, 2.0);
                note.expressions.f3_ratio = note.expressions.f3_ratio.clamp(0.5, 2.0);
                note.expressions.nasality = note.expressions.nasality.clamp(0.0, 1.0);
                note.expressions.singers_formant =
                    note.expressions.singers_formant.clamp(-1.0, 1.0);
                note.expressions.velocity = note.expressions.velocity.clamp(0.0, 200.0);
                note.expressions.dynamics = note.expressions.dynamics.clamp(-240.0, 120.0);
                note.expressions.pitch_delta = note.expressions.pitch_delta.clamp(-1200.0, 1200.0);
                note.expressions.gender = note.expressions.gender.clamp(-100.0, 100.0);
                note.expressions.breathiness = note.expressions.breathiness.clamp(0.0, 100.0);
                note.expressions.modulation = note.expressions.modulation.clamp(0.0, 100.0);
                note.expressions.volume = note.expressions.volume.clamp(0.0, 200.0);
                note.expressions.attack = note.expressions.attack.clamp(0.0, 200.0);
                note.expressions.decay = note.expressions.decay.clamp(0.0, 100.0);
                note.vibrato.normalize();
                if !note.pitch_bend.portamento_start_ms.is_finite() {
                    note.pitch_bend.portamento_start_ms = -40.0;
                }
                if !note.pitch_bend.portamento_length_ms.is_finite() {
                    note.pitch_bend.portamento_length_ms = 80.0;
                }
                note.pitch_bend.portamento_start_ms =
                    note.pitch_bend.portamento_start_ms.clamp(-2000.0, 2000.0);
                note.pitch_bend.portamento_length_ms =
                    note.pitch_bend.portamento_length_ms.clamp(1.0, 2000.0);
                if note.pitch_bend.portamento_shape.is_empty() {
                    note.pitch_bend.portamento_shape = "io".to_string();
                }
                note.pitch_bend.points.retain(|point| {
                    point.time_offset_ms.is_finite() && point.pitch_offset_cents.is_finite()
                });
                note.pitch_bend.points.sort_by(|left, right| {
                    left.time_offset_ms
                        .partial_cmp(&right.time_offset_ms)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            }
        }
    }
}

pub fn create_astro_boy_1980_project() -> UProject {
    let mut project = UProject {
        name: "Astro Boy (1980) - Tetsuwan Atom Theme".to_string(),
        bpm: 140.0,
        tracks: SharedVec::from(vec![UTrack::default()]),
        parts: SharedVec::from(vec![UVoicePart::new("Astro Boy Opening Track", 0)]),
        ..UProject::default()
    };

    let ms_per_beat = 60000.0 / 140.0; // ~428.57 ms per quarter beat

    let melody_data = vec![
        ("ra", "C4", 0.0, 1.0),
        ("ra", "D4", 1.0, 1.0),
        ("ra", "E4", 2.0, 1.0),
        ("su", "F4", 3.0, 1.0),
        ("bo", "G4", 4.0, 1.5),
        ("ra", "A4", 5.5, 1.5),
        ("ko", "G4", 7.0, 2.0),
        ("so", "C5", 9.0, 1.0),
        ("ra", "B4", 10.0, 1.0),
        ("wo", "A4", 11.0, 1.0),
        ("ko", "G4", 12.0, 1.5),
        ("e", "F4", 13.5, 1.0),
        ("te", "E4", 14.5, 2.0),
        ("te", "D4", 16.5, 1.0),
        ("tsu", "C4", 17.5, 1.0),
        ("wa", "E4", 18.5, 1.0),
        ("n", "G4", 19.5, 1.0),
        ("a", "C5", 20.5, 2.0),
        ("to", "B4", 22.5, 1.0),
        ("mu", "C5", 23.5, 3.0),
    ];

    let mut notes = Vec::new();
    for (lyric, pitch, beat_offset, beat_dur) in melody_data {
        let pos_ms = beat_offset * ms_per_beat;
        let dur_ms = beat_dur * ms_per_beat;
        let mut note = UNote::new(lyric, pitch, pos_ms, dur_ms);

        if lyric == "a" || lyric == "mu" || lyric == "ko" {
            note.pitch_bend.points = SharedVec::from(vec![
                UPitchBendPoint {
                    time_offset_ms: -40.0,
                    pitch_offset_cents: 0.0,
                    shape: "".to_string(),
                },
                UPitchBendPoint {
                    time_offset_ms: dur_ms * 0.35,
                    pitch_offset_cents: 35.0,
                    shape: "s".to_string(),
                },
                UPitchBendPoint {
                    time_offset_ms: dur_ms * 0.7,
                    pitch_offset_cents: -25.0,
                    shape: "s".to_string(),
                },
                UPitchBendPoint {
                    time_offset_ms: dur_ms,
                    pitch_offset_cents: 0.0,
                    shape: "s".to_string(),
                },
            ]);
        }

        notes.push(note);
    }

    project.parts[0].notes = SharedVec::from(notes);
    project
}

#[cfg(test)]
mod project_tests {
    use super::*;

    #[test]
    fn legacy_track_without_diffsinger_fields_uses_optional_defaults() {
        let legacy_track = serde_json::json!({
            "name": "Legacy",
            "singer": "Old UTAU",
            "volume_db": 0.0,
            "pan": 0.0,
            "mute": false,
            "solo": false
        });
        let track: UTrack = serde_json::from_value(legacy_track).unwrap();
        assert_eq!(track.diffsinger_language, None);
        assert_eq!(track.diffsinger_speaker, None);
        assert_eq!(track.diffsinger_phonemizer, None);
        assert_eq!(track.diffsinger_provider, None);
        assert_eq!(track.voicebank_path, None);
    }

    #[test]
    fn normalize_restores_project_invariants() {
        let mut project = UProject {
            name: "Broken".to_string(),
            bpm: f64::NAN,
            tracks: SharedVec::new(),
            parts: SharedVec::from(vec![UVoicePart {
                name: "Part".to_string(),
                track_index: 2,
                position_ms: -50.0,
                duration_ms: 0.0,
                notes: SharedVec::from(vec![UNote::new("ka", "C4", -10.0, -20.0)]),
                timbre_curve: SharedVec::new(),
            }]),
            ..UProject::default()
        };
        project.normalize();

        assert_eq!(project.bpm, 120.0);
        assert_eq!(project.tracks.len(), 3);
        assert_eq!(project.parts[0].position_ms, 0.0);
        assert_eq!(project.parts[0].notes[0].duration_ms, 1.0);
    }

    #[test]
    fn normalize_repairs_per_phoneme_vocal_controls() {
        let mut project = UProject::default();
        let mut note = UNote::new("k a", "C4", 0.0, 400.0);
        note.phoneme_overrides.push(UPhonemeOverride {
            index: 0,
            envelope: Some(UtauEnvelope {
                p2: f64::NAN,
                ..Default::default()
            }),
            vibrato: Some(VibratoParam {
                period_ms: f64::NAN,
                ..Default::default()
            }),
            pitch_bend: Some(UPitchBend {
                portamento_length_ms: f64::INFINITY,
                points: SharedVec::from(vec![UPitchBendPoint {
                    time_offset_ms: f64::NAN,
                    pitch_offset_cents: 0.0,
                    shape: String::new(),
                }]),
                ..Default::default()
            }),
            consonant_timing_offset_ms: Some(f64::INFINITY),
            ..Default::default()
        });
        project.parts[0].notes.push(note);

        project.normalize();
        let override_ = &project.parts[0].notes[0].phoneme_overrides[0];
        assert_eq!(override_.envelope.as_ref().unwrap().p2, 5.0);
        assert_eq!(override_.vibrato.as_ref().unwrap().period_ms, 175.0);
        assert_eq!(
            override_.pitch_bend.as_ref().unwrap().portamento_length_ms,
            80.0
        );
        assert!(override_.pitch_bend.as_ref().unwrap().points.is_empty());
        assert_eq!(override_.consonant_timing_offset_ms, Some(0.0));
    }

    #[test]
    fn normalize_restores_a_safe_time_signature() {
        let mut project = UProject::default();
        project.time_signature_numerator = 0;
        project.time_signature_denominator = 3;
        project.normalize();

        assert_eq!(project.time_signature_numerator, 1);
        assert_eq!(project.time_signature_denominator, 4);
    }

    #[test]
    fn normalize_deduplicates_and_orders_project_extensions() {
        let mut project = UProject::default();
        project.extensions = vec![
            UProjectExtension {
                id: " org.example.b ".into(),
                version: "1".into(),
                origin: "b".into(),
                manifest_fingerprint: "2".into(),
            },
            UProjectExtension {
                id: "org.example.a".into(),
                version: "1".into(),
                origin: "a".into(),
                manifest_fingerprint: "1".into(),
            },
            UProjectExtension {
                id: "org.example.b".into(),
                version: "1".into(),
                origin: "b".into(),
                manifest_fingerprint: "2".into(),
            },
        ];
        project.normalize();

        assert_eq!(project.extensions.len(), 2);
        assert_eq!(project.extensions[0].id, "org.example.a");
        assert_eq!(project.extensions[1].id, "org.example.b");
    }

    #[test]
    fn tempo_change_preserves_beat_positions() {
        let mut project = UProject {
            bpm: 120.0,
            ..UProject::default()
        };
        project.parts[0].position_ms = 500.0;
        let mut note = UNote::new("a", "C4", 1_000.0, 250.0);
        note.pitch_bend.points.push(UPitchBendPoint {
            time_offset_ms: 125.0,
            pitch_offset_cents: 50.0,
            shape: "s".to_string(),
        });
        project.parts[0].notes.push(note);

        let scale = project.set_bpm_preserving_beats(60.0).unwrap();

        assert_eq!(scale, 2.0);
        assert_eq!(project.bpm, 60.0);
        assert_eq!(project.parts[0].position_ms, 1_000.0);
        assert_eq!(project.parts[0].notes[0].position_ms, 2_000.0);
        assert_eq!(project.parts[0].notes[0].duration_ms, 500.0);
        assert_eq!(
            project.parts[0].notes[0].pitch_bend.points[0].time_offset_ms,
            250.0
        );
    }

    #[test]
    fn invalid_tempo_is_rejected_without_changing_project() {
        let mut project = UProject::default();
        let original = project.parts[0].position_ms;

        assert_eq!(project.set_bpm_preserving_beats(f64::NAN), None);
        assert_eq!(project.bpm, 120.0);
        assert_eq!(project.parts[0].position_ms, original);
    }

    #[test]
    fn markers_normalize_sort_and_follow_tempo_changes() {
        let mut project = UProject::default();
        project.markers = SharedVec::from(vec![
            UProjectMarker {
                name: "  Chorus  ".to_string(),
                position_ms: 2_000.0,
                color: Some("#00ffaa".to_string()),
            },
            UProjectMarker {
                name: " ".to_string(),
                position_ms: f64::NAN,
                color: Some("not-a-color".to_string()),
            },
        ]);
        project.normalize();
        assert_eq!(project.markers[0].name, "Marcador 2");
        assert_eq!(project.markers[0].position_ms, 0.0);
        assert_eq!(project.markers[0].color, None);
        assert_eq!(project.markers[1].name, "Chorus");
        assert_eq!(project.markers[1].color.as_deref(), Some("#00ffaa"));

        project.set_bpm_preserving_beats(240.0);
        assert_eq!(project.markers[1].position_ms, 1_000.0);
    }

    #[test]
    fn sections_normalize_and_follow_tempo_changes() {
        let mut project = UProject::default();
        project.sections = SharedVec::from(vec![
            UProjectSection::new("  Chorus  ", 2_000.0, 1_000.0),
            UProjectSection {
                name: " ".to_string(),
                start_ms: f64::NAN,
                end_ms: f64::NAN,
                color: Some("bad".to_string()),
            },
        ]);
        project.normalize();
        assert_eq!(project.sections[0].name, "Seção 2");
        assert_eq!(project.sections[0].start_ms, 0.0);
        assert_eq!(project.sections[0].end_ms, 0.0);
        assert_eq!(project.sections[0].color, None);
        assert_eq!(project.sections[1].name, "Chorus");
        assert_eq!(project.sections[1].start_ms, 2_000.0);
        assert_eq!(project.sections[1].end_ms, 2_000.0);

        project.set_bpm_preserving_beats(240.0);
        assert_eq!(project.sections[1].start_ms, 1_000.0);
        assert_eq!(project.sections[1].end_ms, 1_000.0);
    }

    #[test]
    fn hand_drawn_pitch_after_onset_keeps_automatic_portamento() {
        let bend = UPitchBend {
            points: SharedVec::from(vec![UPitchBendPoint {
                time_offset_ms: 30.0,
                pitch_offset_cents: 25.0,
                shape: "l".to_string(),
            }]),
            ..UPitchBend::default()
        };

        let points = bend.effective_points(Some(60), 62, true);
        assert_eq!(points[0].time_offset_ms, -40.0);
        assert_eq!(points[0].pitch_offset_cents, -200.0);
        assert!(points.iter().any(|point| {
            (point.time_offset_ms - 30.0).abs() < 1e-6
                && (point.pitch_offset_cents - 25.0).abs() < 1e-6
        }));
    }

    #[test]
    fn test_reset_all_parameters_restores_defaults() {
        let mut note = UNote::new("ka", "A4", 480.0, 480.0);
        note.expressions.dynamics = 45.0;
        note.expressions.gender = -20.0;
        note.expressions.breathiness = 30.0;
        note.expressions.velocity = 150.0;
        note.expressions.consonant_velocity = 120.0;
        note.expressions.modulation = 50.0;
        note.expressions.volume = 80.0;
        note.expressions.attack = 110.0;
        note.expressions.decay = 25.0;
        note.expressions.consonant_timing_offset_ms = 15.0;
        note.expressions.preutter_offset_ms = -10.0;
        note.expressions.overlap_offset_ms = 8.0;
        note.flags = "g-5BRE50".to_string();
        note.phoneme_durations_ms = vec![120.0, 360.0];
        note.vibrato.depth_cents = 60.0;
        note.envelope.p1 = 20.0;
        note.pitch_bend.points.push(UPitchBendPoint {
            time_offset_ms: 50.0,
            pitch_offset_cents: 20.0,
            shape: "s".to_string(),
        });

        note.reset_all_parameters();

        assert_eq!(note.lyric, "ka");
        assert_eq!(note.pitch, "A4");
        assert_eq!(note.position_ms, 480.0);
        assert_eq!(note.duration_ms, 480.0);
        assert_eq!(note.expressions.dynamics, 0.0);
        assert_eq!(note.expressions.gender, 0.0);
        assert_eq!(note.expressions.breathiness, 0.0);
        assert_eq!(note.expressions.velocity, 100.0);
        assert_eq!(note.expressions.consonant_velocity, 100.0);
        assert_eq!(note.expressions.modulation, 0.0);
        assert_eq!(note.expressions.volume, 100.0);
        assert_eq!(note.expressions.attack, 100.0);
        assert_eq!(note.expressions.decay, 0.0);
        assert_eq!(note.expressions.consonant_timing_offset_ms, 0.0);
        assert_eq!(note.expressions.preutter_offset_ms, 0.0);
        assert_eq!(note.expressions.overlap_offset_ms, 0.0);
        assert!(note.flags.is_empty());
        assert!(note.phoneme_durations_ms.is_empty());
        assert_eq!(note.vibrato.length_pct, 0.0);
        assert_eq!(note.envelope.p1, 0.0);
        assert_eq!(note.envelope.p2, 5.0);
        assert!(note.pitch_bend.points.is_empty());
    }

    #[test]
    fn test_portamento_and_envelope_isolation() {
        let mut note = UNote::new("ka", "C4", 0.0, 480.0);
        note.envelope.p1 = 15.0;
        note.envelope.p2 = 45.0;
        note.envelope.p3 = 30.0;
        note.envelope.p4 = 10.0;
        note.envelope.p5 = 55.0;
        note.envelope.v1 = 20.0;
        note.envelope.v2 = 90.0;
        note.envelope.crossfade_ms = 25.0;

        let env_snapshot = note.envelope.clone();

        // Mutating portamento / pitch bend must leave the envelope 100% untouched
        note.pitch_bend.portamento_start_ms = -55.0;
        note.pitch_bend.portamento_length_ms = 110.0;
        note.pitch_bend.portamento_shape = "io".to_string();
        note.pitch_bend.ensure_portamento(Some(58), 60, true);

        assert_eq!(note.envelope, env_snapshot);
        assert_eq!(note.pitch_bend.points.len(), 2);
    }

    #[test]
    fn imported_phoneme_policy_defaults_to_preserve_and_recalculate_is_explicit() {
        let mut project = UProject::default();
        project.parts.push(UVoicePart::new("Imported", 0));
        project.parts[0]
            .notes
            .push(UNote::new("ka", "C4", 0.0, 400.0));
        let note = &mut project.parts[0].notes[0];
        note.phonetic_hint = Some("a k".to_string());
        note.phoneme_durations_ms = vec![80.0, 320.0];
        note.phoneme_overrides.push(UPhonemeOverride {
            index: 0,
            phoneme: Some("a".to_string()),
            ..UPhonemeOverride::default()
        });
        assert_eq!(
            project.imported_phoneme_policy,
            ImportedPhonemePolicy::Preserve
        );

        project.recalculate_imported_phonemes();
        let note = &project.parts[0].notes[0];
        assert!(note.phonetic_hint.is_none());
        assert!(note.phoneme_durations_ms.is_empty());
        assert!(note.phoneme_overrides.is_empty());
    }

    #[test]
    fn track_bus_group_and_mix_automation_interpolate_and_normalize() {
        let mut project = UProject::default();
        let track = &mut project.tracks[0];
        track.bus_group = Some("  Lead  ".to_string());
        track.volume_db = -2.0;
        track.pan = 0.0;
        track.volume_automation = SharedVec::from(vec![
            UExpressionPoint {
                time_offset_ms: 1_000.0,
                value: -6.0,
            },
            UExpressionPoint {
                time_offset_ms: 0.0,
                value: 0.0,
            },
        ]);
        track.pan_automation = SharedVec::from(vec![
            UExpressionPoint {
                time_offset_ms: 0.0,
                value: -0.5,
            },
            UExpressionPoint {
                time_offset_ms: 1_000.0,
                value: 0.5,
            },
        ]);
        project.normalize();

        let track = &project.tracks[0];
        assert_eq!(track.bus_group.as_deref(), Some("Lead"));
        assert!((track.volume_db_at_ms(500.0) - (-5.0)).abs() < 1e-6);
        assert!((track.pan_at_ms(500.0) - 0.0).abs() < 1e-6);
        assert!((track.pan_at_ms(0.0) - (-0.5)).abs() < 1e-6);
        assert!((track.pan_at_ms(1_000.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn uproject_structural_sharing_and_revision_serde_compatibility() {
        let mut base = UProject::default();
        base.tracks.push(UTrack {
            name: "Harmony".into(),
            ..UTrack::default()
        });
        base.parts.push(UVoicePart::new("Harmony Part", 1));
        base.parts[0].notes.push(UNote::new("ka", "C4", 0.0, 480.0));
        base.parts[1].notes.push(UNote::new("ma", "E4", 0.0, 480.0));

        let mut edited = base.clone();
        assert!(base.shares_heavy_collections(&edited));
        assert_eq!(base.revision(), edited.revision());

        // Mutate only part 0's notes: tracks and part 1's notes must remain shared.
        edited.parts[0]
            .notes
            .push(UNote::new("fe", "G4", 480.0, 480.0));
        let rev_after = edited.bump_revision();
        assert!(rev_after > base.revision());
        assert!(base.tracks.ptr_eq(&edited.tracks));
        assert!(!base.parts.ptr_eq(&edited.parts));
        assert!(!base.parts[0].notes.ptr_eq(&edited.parts[0].notes));
        assert!(base.parts[1].notes.ptr_eq(&edited.parts[1].notes));
        assert!(base.parts[1]
            .timbre_curve
            .ptr_eq(&edited.parts[1].timbre_curve));

        // Revision is excluded from serde and PartialEq.
        let json = serde_json::to_string(&edited).expect("serialize UProject");
        assert!(!json.contains("\"revision\""));
        let decoded: UProject = serde_json::from_str(&json).expect("deserialize UProject");
        assert_eq!(decoded, edited);
    }
}
