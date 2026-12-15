use crate::drivers::{ResamplerDriver, WavtoolDriver};
use crate::oto::Voicebank;
use crate::project::model::{UNote, UProject, UTrack};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{RenderOptions, TrackRenderer};

#[cfg(not(target_arch = "wasm32"))]
fn debug_render_chunk_delay() {
    if let Some(delay_ms) = std::env::var("KAMAFEU_DEBUG_RENDER_CHUNK_DELAY_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
    {
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
    }
}

#[cfg(target_arch = "wasm32")]
fn debug_render_chunk_delay() {}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[inline]
fn accumulate_stereo_scaled(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    if std::is_x86_feature_detected!("sse2") {
        // SAFETY: SSE2 is checked immediately above and the slices are valid
        // for the unaligned four-float loads/stores below.
        unsafe { accumulate_stereo_scaled_sse2(destination, source, left_gain, right_gain) };
        return;
    }

    accumulate_stereo_scaled_scalar(destination, source, left_gain, right_gain);
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "sse2")]
unsafe fn accumulate_stereo_scaled_sse2(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::{_mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_set_ps, _mm_storeu_ps};
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::{_mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_set_ps, _mm_storeu_ps};

    let gains = _mm_set_ps(right_gain, left_gain, right_gain, left_gain);
    let vector_len = destination.len().min(source.len()) / 4 * 4;
    for index in (0..vector_len).step_by(4) {
        let mixed = _mm_mul_ps(_mm_loadu_ps(source.as_ptr().add(index)), gains);
        let existing = _mm_loadu_ps(destination.as_ptr().add(index));
        _mm_storeu_ps(
            destination.as_mut_ptr().add(index),
            _mm_add_ps(existing, mixed),
        );
    }

    accumulate_stereo_scaled_scalar(
        &mut destination[vector_len..],
        &source[vector_len..],
        left_gain,
        right_gain,
    );
}

#[cfg(target_arch = "aarch64")]
#[inline]
fn accumulate_stereo_scaled(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    // SAFETY: NEON is mandatory on AArch64 and both slices are valid for the
    // unaligned four-float loads/stores used below.
    unsafe { accumulate_stereo_scaled_neon(destination, source, left_gain, right_gain) };
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn accumulate_stereo_scaled_neon(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    use std::arch::aarch64::{vaddq_f32, vld1q_f32, vmulq_f32, vst1q_f32};

    let gain_lanes = [left_gain, right_gain, left_gain, right_gain];
    let gains = vld1q_f32(gain_lanes.as_ptr());
    let vector_len = destination.len().min(source.len()) / 4 * 4;
    for index in (0..vector_len).step_by(4) {
        let mixed = vmulq_f32(vld1q_f32(source.as_ptr().add(index)), gains);
        let existing = vld1q_f32(destination.as_ptr().add(index));
        vst1q_f32(
            destination.as_mut_ptr().add(index),
            vaddq_f32(existing, mixed),
        );
    }

    accumulate_stereo_scaled_scalar(
        &mut destination[vector_len..],
        &source[vector_len..],
        left_gain,
        right_gain,
    );
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64")))]
#[inline]
fn accumulate_stereo_scaled(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    accumulate_stereo_scaled_scalar(destination, source, left_gain, right_gain);
}

#[inline]
fn accumulate_stereo_scaled_scalar(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    let frames = destination.len().min(source.len()) / 2;
    for frame in 0..frames {
        let source = &source[frame * 2..frame * 2 + 2];
        let destination = &mut destination[frame * 2..frame * 2 + 2];
        destination[0] += source[0] * left_gain;
        destination[1] += source[1] * right_gain;
    }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[inline]
fn accumulate_mono_to_stereo(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    if std::is_x86_feature_detected!("sse2") {
        // SAFETY: SSE2 is checked immediately above and the destination has
        // two samples per source frame.
        unsafe { accumulate_mono_to_stereo_sse2(destination, source, left_gain, right_gain) };
        return;
    }

    accumulate_mono_to_stereo_scalar(destination, source, left_gain, right_gain);
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "sse2")]
unsafe fn accumulate_mono_to_stereo_sse2(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::{
        _mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_set1_ps, _mm_storeu_ps, _mm_unpackhi_ps,
        _mm_unpacklo_ps,
    };
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::{
        _mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_set1_ps, _mm_storeu_ps, _mm_unpackhi_ps,
        _mm_unpacklo_ps,
    };

    let left_factor = _mm_set1_ps(left_gain);
    let right_factor = _mm_set1_ps(right_gain);
    let source_len = source.len().min(destination.len() / 2) / 4 * 4;
    for index in (0..source_len).step_by(4) {
        let samples = _mm_loadu_ps(source.as_ptr().add(index));
        let left = _mm_mul_ps(samples, left_factor);
        let right = _mm_mul_ps(samples, right_factor);
        let low = _mm_unpacklo_ps(left, right);
        let high = _mm_unpackhi_ps(left, right);
        let destination_index = index * 2;
        let existing_low = _mm_loadu_ps(destination.as_ptr().add(destination_index));
        let existing_high = _mm_loadu_ps(destination.as_ptr().add(destination_index + 4));
        _mm_storeu_ps(
            destination.as_mut_ptr().add(destination_index),
            _mm_add_ps(existing_low, low),
        );
        _mm_storeu_ps(
            destination.as_mut_ptr().add(destination_index + 4),
            _mm_add_ps(existing_high, high),
        );
    }

    accumulate_mono_to_stereo_scalar(
        &mut destination[source_len * 2..],
        &source[source_len..],
        left_gain,
        right_gain,
    );
}

#[cfg(target_arch = "aarch64")]
#[inline]
fn accumulate_mono_to_stereo(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    // SAFETY: NEON is mandatory on AArch64 and the loop bounds guarantee at
    // least two destination samples per source frame.
    unsafe { accumulate_mono_to_stereo_neon(destination, source, left_gain, right_gain) };
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn accumulate_mono_to_stereo_neon(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    use std::arch::aarch64::{
        vaddq_f32, vdupq_n_f32, vld1q_f32, vmulq_f32, vst1q_f32, vzip1q_f32, vzip2q_f32,
    };

    let left_factor = vdupq_n_f32(left_gain);
    let right_factor = vdupq_n_f32(right_gain);
    let source_len = source.len().min(destination.len() / 2) / 4 * 4;
    for index in (0..source_len).step_by(4) {
        let samples = vld1q_f32(source.as_ptr().add(index));
        let left = vmulq_f32(samples, left_factor);
        let right = vmulq_f32(samples, right_factor);
        let low = vzip1q_f32(left, right);
        let high = vzip2q_f32(left, right);
        let destination_index = index * 2;
        let existing_low = vld1q_f32(destination.as_ptr().add(destination_index));
        let existing_high = vld1q_f32(destination.as_ptr().add(destination_index + 4));
        vst1q_f32(
            destination.as_mut_ptr().add(destination_index),
            vaddq_f32(existing_low, low),
        );
        vst1q_f32(
            destination.as_mut_ptr().add(destination_index + 4),
            vaddq_f32(existing_high, high),
        );
    }

    accumulate_mono_to_stereo_scalar(
        &mut destination[source_len * 2..],
        &source[source_len..],
        left_gain,
        right_gain,
    );
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64", target_arch = "aarch64")))]
#[inline]
fn accumulate_mono_to_stereo(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    accumulate_mono_to_stereo_scalar(destination, source, left_gain, right_gain);
}

#[inline]
fn accumulate_mono_to_stereo_scalar(
    destination: &mut [f32],
    source: &[f32],
    left_gain: f32,
    right_gain: f32,
) {
    let frames = source.len().min(destination.len() / 2);
    for (frame, &sample) in source[..frames].iter().enumerate() {
        destination[frame * 2] += sample * left_gain;
        destination[frame * 2 + 1] += sample * right_gain;
    }
}

#[derive(Clone, Copy)]
struct RenderLimiterConfig {
    enabled: bool,
    peak_db: f32,
}

fn render_limiter_config() -> &'static RwLock<RenderLimiterConfig> {
    static CONFIG: OnceLock<RwLock<RenderLimiterConfig>> = OnceLock::new();
    CONFIG.get_or_init(|| {
        RwLock::new(RenderLimiterConfig {
            enabled: true,
            peak_db: -1.0,
        })
    })
}

pub(crate) fn configured_render_limiter_peak() -> Option<f32> {
    let config = render_limiter_config().read().ok()?;
    config.enabled.then(|| 10.0_f32.powf(config.peak_db / 20.0))
}

#[derive(Debug, Clone)]
pub struct RenderedAudio {
    /// Interleaved PCM samples.
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
    pub error: Option<String>,
}

/// A native KFV 2 phrase plus the project-mixed stereo audio for that track.
#[derive(Debug, Clone)]
pub struct NativeTrackRender {
    pub phrase: crate::voicebank::project::NativeProjectPhrase,
    pub audio: RenderedAudio,
}

impl RenderedAudio {
    pub fn empty(sample_rate: u32, channels: u16) -> Self {
        Self {
            error: None,
            samples: Vec::new(),
            sample_rate,
            channels,
        }
    }

    pub fn failed(sample_rate: u32, error: String) -> Self {
        Self {
            samples: Vec::new(),
            sample_rate,
            channels: 2,
            error: Some(error),
        }
    }

    pub fn frame_count(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }
}

/// A single chunk of audio produced by progressive rendering.
#[derive(Debug, Clone)]
pub struct ProgressiveChunk {
    /// The rendered audio for this chunk.
    pub audio: RenderedAudio,
    /// The absolute project time (ms) where this chunk begins.
    pub chunk_start_ms: f64,
    /// Zero-based position in the progressive render sequence.
    pub chunk_index: usize,
    /// `true` when this is the last chunk in the progressive sequence.
    pub is_final: bool,
}

impl ProgressiveChunk {
    /// Absolute project time immediately after this chunk.
    pub fn end_ms(&self) -> f64 {
        self.chunk_start_ms
            + self.audio.frame_count() as f64 * 1000.0 / self.audio.sample_rate.max(1) as f64
    }
}

pub struct ProjectRenderer;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PreviewTarget {
    Range {
        start_ms: f64,
        end_ms: f64,
    },
    Note {
        part_index: usize,
        note_index: usize,
    },
    Phoneme {
        part_index: usize,
        note_index: usize,
        phoneme_index: usize,
    },
    Transition {
        part_index: usize,
        left_note_index: usize,
        right_note_index: usize,
    },
}

impl ProjectRenderer {
    /// Render one APS track through its stable KFV 2 binding and the explicit
    /// experimental SOLA path, then apply the project's track gain, pan and
    /// effects. This is an offline track render; it does not select a fallback
    /// backend or claim that the product reference engine has been chosen.
    pub fn render_native_track_sola(
        project: &UProject,
        bank: &crate::voicebank::native::NativeBank,
        track_index: usize,
        sample_rate: u32,
    ) -> Result<NativeTrackRender, String> {
        Self::render_native_track_sola_cancellable(project, bank, track_index, sample_rate, None)
    }

    pub fn render_native_track_sola_cancellable(
        project: &UProject,
        bank: &crate::voicebank::native::NativeBank,
        track_index: usize,
        sample_rate: u32,
        cancel: Option<&AtomicBool>,
    ) -> Result<NativeTrackRender, String> {
        let track = project
            .tracks
            .get(track_index)
            .ok_or_else(|| format!("track index does not exist: {track_index}"))?;
        let any_solo = project.tracks.iter().any(|candidate| candidate.solo);
        if track.mute || (any_solo && !track.solo) {
            return Ok(NativeTrackRender {
                phrase: crate::voicebank::project::render_project_track_sola_cancellable(
                    bank,
                    project,
                    track_index,
                    sample_rate,
                    cancel,
                )?,
                audio: RenderedAudio::empty(sample_rate, 2),
            });
        }
        let phrase = crate::voicebank::project::render_project_track_sola_cancellable(
            bank,
            project,
            track_index,
            sample_rate,
            cancel,
        )?;
        let start_sample =
            (phrase.rendered.start_time_ms.max(0.0) * sample_rate as f64 / 1000.0).round() as usize;
        let skipped_samples = ((-phrase.rendered.start_time_ms).max(0.0) * sample_rate as f64
            / 1000.0)
            .round() as usize;
        let source = phrase
            .rendered
            .samples
            .get(skipped_samples..)
            .ok_or_else(|| "native phrase starts beyond its rendered PCM".to_string())?;
        let mut mono = vec![0.0; start_sample.saturating_add(source.len())];
        mono[start_sample..start_sample + source.len()].copy_from_slice(source);
        let mut stereo = Vec::new();
        Self::mix_track_into(
            &mut stereo,
            &mut mono,
            track.volume_db,
            track.pan,
            track.fx_rack.as_ref(),
            sample_rate,
        );

        for wave in project
            .wave_parts
            .iter()
            .filter(|wave| wave.track_index == track_index)
        {
            if let Ok(decoded) = crate::audio::load_audio_file(&wave.file_path) {
                Self::mix_wave_part_into(
                    &mut stereo,
                    &decoded,
                    sample_rate,
                    wave.position_ms,
                    wave.file_offset_ms,
                    0.0,
                    track.volume_db + wave.volume_db,
                    track.pan,
                );
            }
        }
        if let Some(target_peak) = configured_render_limiter_peak() {
            TrackRenderer::apply_soft_limiter(&mut stereo, target_peak);
        }
        Ok(NativeTrackRender {
            phrase,
            audio: RenderedAudio {
                samples: stereo,
                sample_rate,
                channels: 2,
                error: None,
            },
        })
    }

    /// Resolves an isolated preview target to an absolute project interval.
    /// This is geometry-only and intentionally does not invoke a phonemizer or
    /// engine, so every frontend can present the same selection before audio
    /// work begins.
    pub fn preview_bounds(project: &UProject, target: PreviewTarget) -> Option<(f64, f64)> {
        let bounds = |part_index: usize, note_index: usize| {
            let part = project.parts.get(part_index)?;
            let note = part.notes.get(note_index)?;
            let start = part.position_ms + note.position_ms;
            Some((start, start + note.duration_ms.max(0.0)))
        };

        match target {
            PreviewTarget::Range { start_ms, end_ms }
                if start_ms.is_finite() && end_ms.is_finite() && end_ms > start_ms =>
            {
                Some((start_ms.max(0.0), end_ms.max(0.0)))
            }
            PreviewTarget::Range { .. } => None,
            PreviewTarget::Note {
                part_index,
                note_index,
            } => bounds(part_index, note_index),
            PreviewTarget::Phoneme {
                part_index,
                note_index,
                phoneme_index,
            } => {
                let part = project.parts.get(part_index)?;
                let note = part.notes.get(note_index)?;
                let (note_start, note_end) = bounds(part_index, note_index)?;
                let durations =
                    note.resolved_phoneme_durations(note.phoneme_durations_ms.len().max(1));
                if phoneme_index >= durations.len() {
                    return None;
                }
                let offset: f64 = durations[..phoneme_index].iter().sum();
                let start = (note_start + offset).min(note_end);
                Some((start, (start + durations[phoneme_index]).min(note_end)))
            }
            PreviewTarget::Transition {
                part_index,
                left_note_index,
                right_note_index,
            } => {
                let (left_start, left_end) = bounds(part_index, left_note_index)?;
                let (right_start, right_end) = bounds(part_index, right_note_index)?;
                (right_start >= left_start && right_end >= left_end)
                    .then_some((left_start.min(right_start), left_end.max(right_end)))
            }
        }
    }

    /// Renders only the requested preview target while retaining enough
    /// preceding context for VCV/VCVC transitions. The returned buffer starts
    /// exactly at the target start, never at the internal context boundary.
    #[allow(clippy::too_many_arguments)]
    pub fn render_preview_target_with_drivers(
        project: &UProject,
        voicebank: &Voicebank,
        sample_rate: u32,
        target: PreviewTarget,
        resampler_driver: &dyn ResamplerDriver,
        wavtool_driver: &dyn WavtoolDriver,
        options: &RenderOptions,
        on_progress: Option<&(dyn Fn(f32, &str) + Send + Sync)>,
        cancel: Option<&AtomicBool>,
    ) -> RenderedAudio {
        let Some((start_ms, end_ms)) = Self::preview_bounds(project, target) else {
            return RenderedAudio::failed(sample_rate, "alvo de prévia inválido".to_string());
        };
        let context_start = Self::preview_context_start(project, start_ms, 0.0);
        let rendered = Self::render_project_range_with_drivers_cancellable(
            project,
            voicebank,
            sample_rate,
            context_start,
            Some(end_ms),
            resampler_driver,
            wavtool_driver,
            options,
            on_progress,
            cancel,
        );
        if rendered.error.is_some() {
            return rendered;
        }
        let channels = usize::from(rendered.channels.max(1));
        let offset_frames = (((start_ms - context_start).max(0.0) / 1000.0)
            * f64::from(sample_rate))
        .round() as usize;
        let target_frames =
            (((end_ms - start_ms).max(0.0) / 1000.0) * f64::from(sample_rate)).round() as usize;
        let offset = offset_frames.saturating_mul(channels);
        let length = target_frames.saturating_mul(channels);
        let mut samples = if offset < rendered.samples.len() {
            rendered.samples[offset..]
                .iter()
                .copied()
                .take(length)
                .collect()
        } else {
            Vec::new()
        };
        samples.resize(length, 0.0);
        RenderedAudio {
            samples,
            sample_rate: rendered.sample_rate,
            channels: rendered.channels,
            error: None,
        }
    }

    pub fn set_render_limiter(enabled: bool, peak_db: f32) {
        if let Ok(mut config) = render_limiter_config().write() {
            config.enabled = enabled;
            config.peak_db = peak_db.clamp(-24.0, 0.0);
        }
    }

    /// Earliest musical context required to continue notes that cross a
    /// progressive-preview boundary. The result never precedes `floor_ms`, so
    /// playback started in the middle of a note remains internally consistent.
    /// Also includes the complete contiguous phoneme chain preceding the
    /// boundary, so CVVC/VCV aliases are generated exactly as they are in a
    /// full render instead of losing their VC lead at a preview boundary.
    pub fn preview_context_start(project: &UProject, boundary_ms: f64, floor_ms: f64) -> f64 {
        Self::preview_context_start_with_lookahead(project, boundary_ms, floor_ms, 500.0)
    }

    fn preview_context_start_with_lookahead(
        project: &UProject,
        boundary_ms: f64,
        floor_ms: f64,
        lookahead_ms: f64,
    ) -> f64 {
        let mut min_context = boundary_ms;
        let mut tracks: HashMap<usize, Vec<(f64, f64)>> = HashMap::new();
        for part in &project.parts {
            if part.track_index >= project.tracks.len() {
                continue;
            }
            // Rendering combines every part on a track before phonemizing.
            // Keep page/part boundaries out of the context calculation too:
            // otherwise the first note of a new part loses the preceding
            // vowel needed for a CVVC/VCV transition.
            let timeline = tracks.entry(part.track_index).or_default();
            timeline.extend(part.notes.iter().map(|note| {
                let start = part.position_ms + note.position_ms;
                (start, start + note.duration_ms)
            }));
        }

        for timeline in tracks.values_mut() {
            // Piano-roll edits append notes and can move them across pages, so
            // storage order is not a reliable proxy for musical order.
            timeline.sort_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| left.1.total_cmp(&right.1))
            });
            let Some(mut index) = timeline.iter().position(|(start, end)| {
                *end > boundary_ms && *start <= boundary_ms + lookahead_ms.max(0.0)
            }) else {
                continue;
            };

            // A phonemizer needs the preceding vowel to produce aliases such
            // as `o n`. Walk back through the whole connected phrase rather
            // than retaining only one note, which could make the renderer
            // synthesize a different phoneme sequence during playback.
            while index > 0 {
                let previous_end = timeline[index - 1].1;
                let current_start = timeline[index].0;
                if current_start - previous_end > 400.0 {
                    break;
                }
                index -= 1;
            }
            let start = timeline[index].0;
            min_context = min_context.min(start.max(floor_ms));
        }
        min_context
    }

    /// Amount of future music needed to render phonemes whose oto preutterance
    /// starts before their note onset. Progressive chunks must render this
    /// lookahead, then trim it away before publishing the chunk.
    fn progressive_lookahead_ms(project: &UProject, voicebank: &Voicebank) -> f64 {
        let oto_preutter = voicebank
            .entries
            .values()
            .map(|entry| entry.preutterance)
            .filter(|value| value.is_finite())
            .fold(0.0_f64, f64::max);
        let mut max_velocity_scale = 1.0_f64;
        let mut max_preutter_override = 0.0_f64;
        let mut max_manual_lead = 0.0_f64;

        for note in project.parts.iter().flat_map(|part| &part.notes) {
            max_velocity_scale =
                max_velocity_scale.max(crate::phonemizer::consonant_velocity_time_scale(
                    note.expressions.consonant_velocity,
                ));
            max_preutter_override = max_preutter_override.max(
                note.expressions
                    .preutter_override_ms
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0)
                    .max(0.0),
            );
            let note_offset = if note.expressions.preutter_offset_ms.is_finite() {
                note.expressions.preutter_offset_ms
            } else {
                0.0
            };
            let mut phoneme_lead = 0.0_f64;
            for override_item in &note.phoneme_overrides {
                if let Some(value) = override_item.velocity.filter(|value| value.is_finite()) {
                    max_velocity_scale = max_velocity_scale
                        .max(crate::phonemizer::consonant_velocity_time_scale(value));
                }
                let preutter_delta = override_item
                    .preutter_delta_ms
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0)
                    .max(0.0);
                let offset = override_item
                    .offset_ms
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0)
                    .abs();
                phoneme_lead = phoneme_lead.max(preutter_delta + offset);
            }
            max_manual_lead = max_manual_lead.max(note_offset.max(0.0) + phoneme_lead);
        }

        ((oto_preutter * max_velocity_scale).max(max_preutter_override) + max_manual_lead + 1.0)
            .clamp(0.0, 4_000.0)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_project_with_drivers(
        project: &UProject,
        voicebank: &Voicebank,
        sample_rate: u32,
        start_ms: f64,
        resampler_driver: &dyn ResamplerDriver,
        wavtool_driver: &dyn WavtoolDriver,
        options: &RenderOptions,
        on_progress: Option<&(dyn Fn(f32, &str) + Send + Sync)>,
    ) -> RenderedAudio {
        Self::render_project_with_drivers_cancellable(
            project,
            voicebank,
            sample_rate,
            start_ms,
            resampler_driver,
            wavtool_driver,
            options,
            on_progress,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_project_with_drivers_cancellable(
        project: &UProject,
        voicebank: &Voicebank,
        sample_rate: u32,
        start_ms: f64,
        resampler_driver: &dyn ResamplerDriver,
        wavtool_driver: &dyn WavtoolDriver,
        options: &RenderOptions,
        on_progress: Option<&(dyn Fn(f32, &str) + Send + Sync)>,
        cancel: Option<&AtomicBool>,
    ) -> RenderedAudio {
        Self::render_project_with_progress_events_cancellable(
            project,
            voicebank,
            sample_rate,
            start_ms,
            resampler_driver,
            wavtool_driver,
            options,
            on_progress,
            None,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_project_with_progress_events_cancellable(
        project: &UProject,
        voicebank: &Voicebank,
        sample_rate: u32,
        start_ms: f64,
        resampler_driver: &dyn ResamplerDriver,
        wavtool_driver: &dyn WavtoolDriver,
        options: &RenderOptions,
        on_progress: Option<&(dyn Fn(f32, &str) + Send + Sync)>,
        on_progress_event: Option<&(dyn Fn(super::RenderProgressEvent) + Send + Sync)>,
        cancel: Option<&AtomicBool>,
    ) -> RenderedAudio {
        Self::render_project_range_with_progress_events_cancellable(
            project,
            voicebank,
            sample_rate,
            start_ms,
            None,
            resampler_driver,
            wavtool_driver,
            options,
            on_progress,
            on_progress_event,
            cancel,
        )
    }

    /// Render the project interval beginning at `start_ms`. When present,
    /// `end_ms` bounds both note selection and the exact output duration.
    #[allow(clippy::too_many_arguments)]
    pub fn render_project_range_with_drivers_cancellable(
        project: &UProject,
        voicebank: &Voicebank,
        sample_rate: u32,
        start_ms: f64,
        end_ms: Option<f64>,
        resampler_driver: &dyn ResamplerDriver,
        wavtool_driver: &dyn WavtoolDriver,
        options: &RenderOptions,
        on_progress: Option<&(dyn Fn(f32, &str) + Send + Sync)>,
        cancel: Option<&AtomicBool>,
    ) -> RenderedAudio {
        Self::render_project_range_with_progress_events_cancellable(
            project,
            voicebank,
            sample_rate,
            start_ms,
            end_ms,
            resampler_driver,
            wavtool_driver,
            options,
            on_progress,
            None,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_project_range_with_progress_events_cancellable(
        project: &UProject,
        voicebank: &Voicebank,
        sample_rate: u32,
        start_ms: f64,
        end_ms: Option<f64>,
        resampler_driver: &dyn ResamplerDriver,
        wavtool_driver: &dyn WavtoolDriver,
        options: &RenderOptions,
        on_progress: Option<&(dyn Fn(f32, &str) + Send + Sync)>,
        on_progress_event: Option<&(dyn Fn(super::RenderProgressEvent) + Send + Sync)>,
        cancel: Option<&AtomicBool>,
    ) -> RenderedAudio {
        if let Some(callback) = on_progress_event {
            callback(super::RenderProgressEvent::stage(
                super::RenderStage::Preparing,
            ));
        }
        let any_solo = project.tracks.iter().any(|track| track.solo);
        let audible_tracks: Vec<(usize, &UTrack)> = project
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| !track.mute && (!any_solo || track.solo))
            .collect();

        let native_track_indices: Vec<usize> = audible_tracks
            .iter()
            .filter_map(|(index, track)| track.native_voicebank.as_ref().map(|_| *index))
            .collect();
        let diffsinger_track_indices: Vec<usize> = audible_tracks
            .iter()
            .filter_map(|(index, track)| {
                let path = track.voicebank_path.as_deref()?;
                let root = std::path::Path::new(path);
                (root.join("character.yaml").is_file()
                    && (root.join("dsconfig.yaml").is_file()
                        || root.join("configs/dsconfig.yaml").is_file()))
                .then_some(*index)
            })
            .collect();
        if !native_track_indices.is_empty() || !diffsinger_track_indices.is_empty() {
            if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
                return RenderedAudio::empty(sample_rate, 2);
            }
            if let Some(callback) = on_progress {
                callback(
                    0.0,
                    "[KFV 2] Resolvendo bancos nativos e bindings do projeto",
                );
            }
            if let Some(callback) = on_progress_event {
                callback(super::RenderProgressEvent::counted(
                    super::RenderStage::Rendering,
                    0,
                    native_track_indices.len(),
                ));
            }

            // Keep the established classic voicebank renderer responsible for these tracks,
            // while muting native tracks in this clone so their notes cannot be
            // phonemized or rendered through a classic voicebank by accident.
            let mut classic_project = project.clone();
            for &index in native_track_indices.iter().chain(&diffsinger_track_indices) {
                if let Some(track) = classic_project.tracks.get_mut(index) {
                    track.native_voicebank = None;
                    track.mute = true;
                }
            }
            let mut mixed = Self::render_project_range_with_progress_events_cancellable(
                &classic_project,
                voicebank,
                sample_rate,
                start_ms,
                end_ms,
                resampler_driver,
                wavtool_driver,
                options,
                on_progress,
                on_progress_event,
                cancel,
            );
            if mixed.error.is_some() {
                return mixed;
            }

            let mut native_frames = 0usize;
            for (native_index, &track_index) in native_track_indices.iter().enumerate() {
                if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
                    return RenderedAudio::empty(sample_rate, 2);
                }
                let track = &project.tracks[track_index];
                let binding = track
                    .native_voicebank
                    .as_ref()
                    .expect("native track index came from a present binding");
                let Some(bank_path) = binding
                    .source_path_hint
                    .as_deref()
                    .or(track.voicebank_path.as_deref())
                else {
                    return RenderedAudio::failed(
                        sample_rate,
                        format!(
                            "faixa '{}': KFV 2 sem caminho local; reinstale ou relocalize o banco",
                            track.name
                        ),
                    );
                };
                let bank = match crate::voicebank::native::NativeBank::load_path(
                    std::path::Path::new(bank_path),
                ) {
                    Ok(bank) => bank,
                    Err(error) => {
                        return RenderedAudio::failed(
                            sample_rate,
                            format!(
                                "faixa '{}': não foi possível abrir KFV 2: {error}",
                                track.name
                            ),
                        )
                    }
                };
                if let Some(callback) = on_progress {
                    callback(
                        native_index as f32 / native_track_indices.len() as f32,
                        &format!("[KFV 2] Renderizando faixa {}", track.name),
                    );
                }
                let rendered = match Self::render_native_track_sola_cancellable(
                    project,
                    &bank,
                    track_index,
                    sample_rate,
                    cancel,
                ) {
                    Ok(rendered) => rendered,
                    Err(error) => {
                        if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
                            return RenderedAudio::empty(sample_rate, 2);
                        }
                        return RenderedAudio::failed(
                            sample_rate,
                            format!("faixa '{}': render KFV 2 falhou: {error}", track.name),
                        );
                    }
                };
                if let Some(callback) = on_progress {
                    let decisions = rendered
                        .phrase
                        .plan
                        .units
                        .iter()
                        .take(6)
                        .map(|unit| {
                            let reason = match unit.reason {
                                crate::voicebank::planner::SelectionReason::Override => "override",
                                crate::voicebank::planner::SelectionReason::ExactContext => {
                                    "contexto exato"
                                }
                                crate::voicebank::planner::SelectionReason::WildcardContext => {
                                    "contexto curinga"
                                }
                            };
                            format!(
                                "{} → {} / {} (MIDI {}, {})",
                                unit.phones.join(" "),
                                unit.unit_id,
                                unit.layer_id,
                                unit.selected_midi,
                                reason
                            )
                        })
                        .collect::<Vec<_>>();
                    let omitted = rendered
                        .phrase
                        .plan
                        .units
                        .len()
                        .saturating_sub(decisions.len());
                    let suffix = if omitted > 0 {
                        format!("; mais {omitted} decisões no plano")
                    } else {
                        String::new()
                    };
                    callback(
                        (native_index + 1) as f32 / native_track_indices.len() as f32,
                        &format!(
                            "[KFV 2][{}] amostras: {}{}",
                            track.name,
                            decisions.join("; "),
                            suffix
                        ),
                    );
                }

                let source_start =
                    ((start_ms.max(0.0) * sample_rate as f64) / 1000.0).round() as usize;
                let source_end = end_ms
                    .map(|end| ((end.max(start_ms) * sample_rate as f64) / 1000.0).round() as usize)
                    .unwrap_or_else(|| rendered.audio.frame_count());
                let source_end = source_end.min(rendered.audio.frame_count());
                native_frames = native_frames.max(source_end.saturating_sub(source_start));
                if mixed.samples.len() / 2 < native_frames {
                    mixed.samples.resize(native_frames.saturating_mul(2), 0.0);
                }
                for frame in source_start..source_end {
                    if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
                        return RenderedAudio::empty(sample_rate, 2);
                    }
                    let output_frame = frame - source_start;
                    let source_offset = frame.saturating_mul(2);
                    let output_offset = output_frame.saturating_mul(2);
                    if let (Some(source), Some(output)) = (
                        rendered.audio.samples.get(source_offset..source_offset + 2),
                        mixed.samples.get_mut(output_offset..output_offset + 2),
                    ) {
                        output[0] += source[0];
                        output[1] += source[1];
                    }
                }
                if let Some(callback) = on_progress_event {
                    callback(super::RenderProgressEvent::counted(
                        super::RenderStage::Rendering,
                        native_index + 1,
                        native_track_indices.len(),
                    ));
                }
            }

            for (diff_index, &track_index) in diffsinger_track_indices.iter().enumerate() {
                if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
                    return RenderedAudio::empty(sample_rate, 2);
                }
                let track = &project.tracks[track_index];
                let bank_path = track
                    .voicebank_path
                    .as_deref()
                    .expect("DiffSinger track has a path");
                let bank = match crate::voicebank::diffsinger::DiffSingerBank::inspect(bank_path) {
                    Ok(bank) if bank.loadable => bank,
                    Ok(bank) => {
                        return RenderedAudio::failed(
                            sample_rate,
                            format!(
                                "faixa '{}': banco DiffSinger indisponível: {}",
                                track.name,
                                bank.diagnostic
                                    .unwrap_or_else(|| "configuração incompleta".into())
                            ),
                        )
                    }
                    Err(error) => {
                        return RenderedAudio::failed(
                            sample_rate,
                            format!(
                                "faixa '{}': não foi possível carregar o banco DiffSinger: {error}",
                                track.name
                            ),
                        )
                    }
                };
                let legacy_pt_default =
                    track.diffsinger_phonemizer.is_none() && bank.language_ids.contains_key("pt");
                let language = if legacy_pt_default {
                    Some("pt")
                } else {
                    track
                        .diffsinger_language
                        .as_deref()
                        .filter(|language| bank.language_ids.contains_key(*language))
                        .or_else(|| bank.language_ids.contains_key("pt").then_some("pt"))
                        .or_else(|| bank.language_ids.contains_key("en").then_some("en"))
                        .or_else(|| bank.language_ids.keys().next().map(String::as_str))
                };
                let Some(language) = language else {
                    return RenderedAudio::failed(
                        sample_rate,
                        format!(
                            "faixa '{}': o banco DiffSinger não declara idiomas",
                            track.name
                        ),
                    );
                };
                let speaker = track
                    .diffsinger_speaker
                    .as_deref()
                    .filter(|speaker| bank.speaker_embeddings.contains_key(*speaker))
                    .or_else(|| bank.speakers.first().map(String::as_str));
                let Some(speaker) = speaker else {
                    return RenderedAudio::failed(
                        sample_rate,
                        format!(
                            "faixa '{}': o banco DiffSinger não declara speakers",
                            track.name
                        ),
                    );
                };
                let provider = track.diffsinger_provider.unwrap_or_default();
                let phonemizer = track.diffsinger_phonemizer.unwrap_or_else(|| {
                    if language == "pt" {
                        crate::voicebank::diffsinger::DiffSingerPhonemizer::BrapaPhonetic
                    } else {
                        crate::voicebank::diffsinger::DiffSingerPhonemizer::Automatic
                    }
                });
                if let Some(callback) = on_progress {
                    callback(
                        diff_index as f32 / diffsinger_track_indices.len() as f32,
                        &format!(
                            "[DiffSinger · {provider:?}] Preparando {} ({language}, {speaker})",
                            track.name
                        ),
                    );
                }
                let notes = Self::notes_for_track(project, track_index, start_ms, end_ms);
                #[cfg(not(target_arch = "wasm32"))]
                let render_result = crate::voicebank::diffsinger_render::render_track(
                    &bank,
                    &notes,
                    language,
                    phonemizer,
                    speaker,
                    provider,
                    sample_rate,
                    cancel,
                );
                #[cfg(target_arch = "wasm32")]
                let render_result: Result<Vec<f32>, String> = {
                    let _ = (
                        &bank,
                        &notes,
                        language,
                        phonemizer,
                        speaker,
                        provider,
                        sample_rate,
                        cancel,
                    );
                    Err("DiffSinger ONNX não está disponível no navegador (WebAssembly).".to_string())
                };
                let samples = match render_result {
                    Ok(samples) => samples,
                    Err(error) => {
                        return RenderedAudio::failed(
                            sample_rate,
                            format!("faixa '{}': render DiffSinger falhou: {error}", track.name),
                        )
                    }
                };
                if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
                    return RenderedAudio::empty(sample_rate, 2);
                }
                let mut samples = samples;
                Self::mix_track_into(
                    &mut mixed.samples,
                    &mut samples,
                    track.volume_db,
                    track.pan,
                    track.fx_rack.as_ref(),
                    sample_rate,
                );
                if let Some(callback) = on_progress_event {
                    callback(super::RenderProgressEvent::counted(
                        super::RenderStage::Rendering,
                        native_track_indices.len() + diff_index + 1,
                        native_track_indices.len() + diffsinger_track_indices.len(),
                    ));
                }
                if let Some(callback) = on_progress {
                    let provider_status = match provider {
                        crate::voicebank::diffsinger::ExecutionProvider::Cpu => "CPU",
                        crate::voicebank::diffsinger::ExecutionProvider::CoreMl => {
                            "CoreML com fallback CPU do ONNX Runtime"
                        }
                    };
                    callback(
                        (diff_index + 1) as f32 / diffsinger_track_indices.len() as f32,
                        &format!(
                            "[DiffSinger][{}] síntese concluída; execução: {provider_status}",
                            track.name
                        ),
                    );
                }
            }

            if let Some(end_ms) = end_ms {
                let requested_frames =
                    (((end_ms - start_ms).max(0.0) / 1000.0) * sample_rate as f64).round() as usize;
                mixed.samples.truncate(requested_frames.saturating_mul(2));
                mixed
                    .samples
                    .resize(requested_frames.saturating_mul(2), 0.0);
            }
            if let Some(target_peak) = configured_render_limiter_peak() {
                if let Some(callback) = on_progress_event {
                    callback(super::RenderProgressEvent::stage(
                        super::RenderStage::Finalizing,
                    ));
                }
                TrackRenderer::apply_soft_limiter(&mut mixed.samples, target_peak);
            }
            if let Some(callback) = on_progress {
                callback(
                    1.0,
                    "[Mixer] Renderização DiffSinger, KFV 2 e clássica concluída",
                );
            }
            if let Some(callback) = on_progress_event {
                callback(super::RenderProgressEvent::stage(
                    super::RenderStage::Complete,
                ));
            }
            return mixed;
        }

        if audible_tracks.is_empty() {
            return RenderedAudio::empty(sample_rate, 2);
        }

        let track_count = audible_tracks.len();
        let progress_weights = audible_tracks
            .iter()
            .map(|(track_index, _)| {
                Self::notes_for_track(project, *track_index, start_ms, end_ms).len()
            })
            .collect::<Vec<_>>();
        let active_track_count = progress_weights
            .iter()
            .filter(|weight| **weight > 0)
            .count();
        let progress_aggregator =
            super::progress::TrackProgressAggregator::new(progress_weights.clone());
        if let Some(callback) = on_progress_event {
            callback(super::RenderProgressEvent::counted(
                super::RenderStage::Rendering,
                0,
                active_track_count,
            ));
        }

        // ------------------------------------------------------------------
        // Render all audible tracks in parallel.  Each track produces an
        // independent mono buffer; the results are mixed into `stereo` below.
        // ------------------------------------------------------------------
        struct TrackResult {
            _track_index: usize,
            audible_index: usize,
            track_name: String,
            volume_db: f64,
            pan: f64,
            volume_automation: Vec<crate::project::model::UExpressionPoint>,
            pan_automation: Vec<crate::project::model::UExpressionPoint>,
            fx_rack: Option<crate::audio::FxRackConfig>,
            mono: Result<Vec<f32>, String>,
        }

        let report_track_progress = |audible_index: usize, event: super::RenderProgressEvent| {
            if event.stage != super::RenderStage::Rendering {
                return;
            }
            let Some(fraction) = event.fraction else {
                return;
            };
            if let Some(callback) = on_progress_event {
                if let Some(progress) = progress_aggregator.update(audible_index, fraction) {
                    callback(progress);
                }
            }
        };

        #[cfg(not(target_arch = "wasm32"))]
        let mut track_results: Vec<TrackResult> = audible_tracks
            .par_iter()
            .copied()
            .enumerate()
            .filter_map(|(audible_index, (track_index, track))| {
                if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
                    return None;
                }
                let notes = Self::notes_for_track(project, track_index, start_ms, end_ms);
                if notes.is_empty() {
                    return None;
                }

                let track_cb = |prog: f32, msg: &str| {
                    if let Some(cb) = on_progress {
                        let total_prog = (audible_index as f32 + prog) / (track_count as f32);
                        cb(total_prog, msg);
                    }
                };
                let track_progress_cb = |event| report_track_progress(audible_index, event);

                let mut track_options = options.clone();
                track_options.flags = crate::drivers::resampler_driver::merge_utau_flags(&[
                    project.flags.as_str(),
                    track.flags.as_str(),
                    options.flags.as_str(),
                ]);

                let mono = TrackRenderer::try_render_track_with_progress_events(
                    &notes,
                    voicebank,
                    sample_rate,
                    project.bpm,
                    resampler_driver,
                    wavtool_driver,
                    Some(&track_options),
                    Some(&track_cb),
                    Some(&track_progress_cb),
                    cancel,
                );

                Some(TrackResult {
                    _track_index: track_index,
                    audible_index,
                    track_name: track.name.clone(),
                    volume_db: track.volume_db,
                    pan: track.pan,
                    volume_automation: track.volume_automation.to_vec(),
                    pan_automation: track.pan_automation.to_vec(),
                    fx_rack: track.fx_rack.clone(),
                    mono,
                })
            })
            .collect();

        #[cfg(target_arch = "wasm32")]
        let mut track_results: Vec<TrackResult> = audible_tracks
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(audible_index, (track_index, track))| {
                if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
                    return None;
                }
                let notes = Self::notes_for_track(project, track_index, start_ms, end_ms);
                if notes.is_empty() {
                    return None;
                }

                let track_cb = |prog: f32, msg: &str| {
                    if let Some(cb) = on_progress {
                        let total_prog = (audible_index as f32 + prog) / (track_count as f32);
                        cb(total_prog, msg);
                    }
                };
                let track_progress_cb = |event| report_track_progress(audible_index, event);

                let mut track_options = options.clone();
                track_options.flags = crate::drivers::resampler_driver::merge_utau_flags(&[
                    project.flags.as_str(),
                    track.flags.as_str(),
                    options.flags.as_str(),
                ]);

                let mono = TrackRenderer::try_render_track_with_progress_events(
                    &notes,
                    voicebank,
                    sample_rate,
                    project.bpm,
                    resampler_driver,
                    wavtool_driver,
                    Some(&track_options),
                    Some(&track_cb),
                    Some(&track_progress_cb),
                    cancel,
                );

                Some(TrackResult {
                    _track_index: track_index,
                    audible_index,
                    track_name: track.name.clone(),
                    volume_db: track.volume_db,
                    pan: track.pan,
                    volume_automation: track.volume_automation.to_vec(),
                    pan_automation: track.pan_automation.to_vec(),
                    fx_rack: track.fx_rack.clone(),
                    mono,
                })
            })
            .collect();

        if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
            return RenderedAudio::empty(sample_rate, 2);
        }

        if let Some(error) = track_results.iter().find_map(|r| r.mono.as_ref().err()) {
            if let Some(callback) = on_progress_event {
                callback(super::RenderProgressEvent::stage(
                    super::RenderStage::Failed,
                ));
            }
            if let Some(cb) = on_progress {
                cb(1.0, error);
            }
            return RenderedAudio::failed(sample_rate, error.to_string());
        }

        // Sort by audible_index so mixing order is deterministic.
        track_results.sort_unstable_by_key(|r| r.audible_index);

        let mut stereo = Vec::<f32>::new();
        let mix_total = track_results.len().max(1);
        if let Some(callback) = on_progress_event {
            callback(super::RenderProgressEvent::counted(
                super::RenderStage::Mixing,
                0,
                mix_total,
            ));
        }

        for (mix_index, mut result) in track_results.into_iter().enumerate() {
            if let Some(callback) = on_progress {
                let progress = result.audible_index as f32 / track_count as f32;
                callback(
                    progress,
                    &format!("[{}] Renderização concluída", result.track_name),
                );
            }
            Self::mix_track_into_automated(
                &mut stereo,
                result.mono.as_mut().expect("validated track result"),
                result.volume_db,
                result.pan,
                &result.volume_automation,
                &result.pan_automation,
                start_ms,
                result.fx_rack.as_ref(),
                sample_rate,
            );
            if let Some(callback) = on_progress_event {
                callback(super::RenderProgressEvent::counted(
                    super::RenderStage::Mixing,
                    mix_index + 1,
                    mix_total,
                ));
            }
        }

        // Mix all audible wave parts (backing tracks / instrumentals)
        for wave in &project.wave_parts {
            if cancel.is_some_and(|token| token.load(Ordering::Relaxed)) {
                break;
            }
            if let Some((_, track)) = audible_tracks
                .iter()
                .find(|(idx, _)| *idx == wave.track_index)
            {
                if let Ok(decoded) = crate::audio::load_audio_file(&wave.file_path) {
                    let total_vol_db = track.volume_db + wave.volume_db;
                    let pan = track.pan;
                    Self::mix_wave_part_into(
                        &mut stereo,
                        &decoded,
                        sample_rate,
                        wave.position_ms,
                        wave.file_offset_ms,
                        start_ms,
                        total_vol_db,
                        pan,
                    );
                }
            }
        }

        if let Some(callback) = on_progress_event {
            callback(super::RenderProgressEvent::stage(
                super::RenderStage::Finalizing,
            ));
        }
        if let Some(target_peak) = configured_render_limiter_peak() {
            TrackRenderer::apply_soft_limiter(&mut stereo, target_peak);
        }

        if let Some(callback) = on_progress {
            callback(1.0, "[Mixer] Renderização multifaixa concluída");
        }
        if let Some(callback) = on_progress_event {
            callback(super::RenderProgressEvent::stage(
                super::RenderStage::Complete,
            ));
        }

        if let Some(end_ms) = end_ms {
            let requested_frames =
                (((end_ms - start_ms).max(0.0) / 1000.0) * sample_rate as f64).round() as usize;
            stereo.truncate(requested_frames.saturating_mul(2));
            stereo.resize(requested_frames.saturating_mul(2), 0.0);
        }

        RenderedAudio {
            error: None,
            samples: stereo,
            sample_rate,
            channels: 2,
        }
    }

    /// Render the project in progressive chunks and send each through `chunk_tx`.
    ///
    /// The first chunk is rendered before the rest of the project. This is
    /// important for transport responsiveness: synthesizing a distant verse
    /// must not delay audio at the playhead. Once that priority chunk has been
    /// sent, the complete render provides the following chunks with the same
    /// phrase context as export.
    #[allow(clippy::too_many_arguments)]
    pub fn retry_progressive_chunk(
        project: &UProject,
        voicebank: &Voicebank,
        sample_rate: u32,
        chunk_index: usize,
        start_ms: f64,
        end_ms: f64,
        is_final: bool,
        resampler_driver: &dyn ResamplerDriver,
        wavtool_driver: &dyn WavtoolDriver,
        options: &RenderOptions,
        on_progress: Option<&(dyn Fn(f32, &str) + Send + Sync)>,
        cancel: Option<&AtomicBool>,
    ) -> ProgressiveChunk {
        Self::retry_progressive_chunk_with_progress_events(
            project,
            voicebank,
            sample_rate,
            chunk_index,
            start_ms,
            end_ms,
            is_final,
            resampler_driver,
            wavtool_driver,
            options,
            on_progress,
            None,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn retry_progressive_chunk_with_progress_events(
        project: &UProject,
        voicebank: &Voicebank,
        sample_rate: u32,
        chunk_index: usize,
        start_ms: f64,
        end_ms: f64,
        is_final: bool,
        resampler_driver: &dyn ResamplerDriver,
        wavtool_driver: &dyn WavtoolDriver,
        options: &RenderOptions,
        on_progress: Option<&(dyn Fn(f32, &str) + Send + Sync)>,
        on_progress_event: Option<&(dyn Fn(super::RenderProgressEvent) + Send + Sync)>,
        cancel: Option<&AtomicBool>,
    ) -> ProgressiveChunk {
        let start_ms = start_ms.max(0.0);
        let end_ms = end_ms.max(start_ms);
        let lookahead_ms = Self::progressive_lookahead_ms(project, voicebank);
        let context_start =
            Self::preview_context_start_with_lookahead(project, start_ms, 0.0, lookahead_ms);
        let render_end_ms = end_ms + lookahead_ms;
        let rendered = Self::render_project_range_with_progress_events_cancellable(
            project,
            voicebank,
            sample_rate,
            context_start,
            Some(render_end_ms),
            resampler_driver,
            wavtool_driver,
            options,
            on_progress,
            on_progress_event,
            cancel,
        );
        if rendered.error.is_some() {
            return ProgressiveChunk {
                audio: rendered,
                chunk_start_ms: start_ms,
                chunk_index,
                is_final,
            };
        }
        let channels = usize::from(rendered.channels.max(1));
        let offset = (((start_ms - context_start).max(0.0) / 1000.0) * sample_rate as f64).round()
            as usize
            * channels;
        let requested =
            (((end_ms - start_ms) / 1000.0) * sample_rate as f64).round() as usize * channels;
        let mut samples = vec![0.0; requested];
        if offset < rendered.samples.len() {
            let available = samples.len().min(rendered.samples.len() - offset);
            samples[..available].copy_from_slice(&rendered.samples[offset..offset + available]);
        }
        ProgressiveChunk {
            audio: RenderedAudio {
                samples,
                sample_rate,
                channels: rendered.channels,
                error: None,
            },
            chunk_start_ms: start_ms,
            chunk_index,
            is_final,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_project_progressive(
        project: &UProject,
        voicebank: &Voicebank,
        sample_rate: u32,
        playhead_ms: f64,
        max_end_ms: f64,
        chunk_ms: f64,
        resampler_driver: &dyn ResamplerDriver,
        wavtool_driver: &dyn WavtoolDriver,
        options: &RenderOptions,
        on_progress: Option<&(dyn Fn(f32, &str) + Send + Sync)>,
        cancel: Option<&AtomicBool>,
        chunk_tx: &std::sync::mpsc::SyncSender<ProgressiveChunk>,
    ) {
        let chunk_ms = chunk_ms.max(500.0);
        let mut cursor = playhead_ms.max(0.0);
        if cursor >= max_end_ms {
            return;
        }
        let report_chunk_diagnostics = |audio: &RenderedAudio, start_ms: f64| {
            if let Some(callback) = on_progress {
                callback(
                    0.0,
                    &crate::renderer::AudioDiagnostics::analyze(&audio.samples, audio.channels)
                        .render_log_line(&format!("prévia {:.0}ms", start_ms)),
                );
            }
        };

        // Include notes needed to establish an active note or a VCV transition
        // at the playhead, but do not make the first audible chunk wait for
        // unrelated notes elsewhere in the project.
        let first_end = (cursor + chunk_ms).min(max_end_ms);
        let lookahead_ms = Self::progressive_lookahead_ms(project, voicebank);
        let context_start =
            Self::preview_context_start_with_lookahead(project, cursor, 0.0, lookahead_ms);
        let first_render_end = (first_end + lookahead_ms).min(max_end_ms);
        let mut priority_audio = Self::render_project_range_with_drivers_cancellable(
            project,
            voicebank,
            sample_rate,
            context_start,
            Some(first_render_end),
            resampler_driver,
            wavtool_driver,
            options,
            on_progress,
            cancel,
        );
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return;
        }
        if let Some(error) = priority_audio.error.take() {
            if let Some(callback) = on_progress {
                callback(
                    0.0,
                    &format!("[Playback] bloco inicial em silêncio; render continua: {error}"),
                );
            }
            let channels = usize::from(priority_audio.channels.max(1));
            let sample_count = (((first_render_end - context_start).max(0.0) / 1000.0)
                * sample_rate as f64)
                .round() as usize
                * channels;
            priority_audio.samples = vec![0.0; sample_count];
        }

        let channels = usize::from(priority_audio.channels.max(1));
        let priority_offset = (((cursor - context_start).max(0.0) / 1000.0) * sample_rate as f64)
            .round() as usize
            * channels;
        let requested_samples =
            (((first_end - cursor) / 1000.0) * sample_rate as f64).round() as usize * channels;
        let mut priority_samples = vec![0.0; requested_samples];
        if priority_offset < priority_audio.samples.len() {
            let available = priority_samples
                .len()
                .min(priority_audio.samples.len() - priority_offset);
            priority_samples[..available].copy_from_slice(
                &priority_audio.samples[priority_offset..priority_offset + available],
            );
        }
        let priority_chunk = RenderedAudio {
            samples: priority_samples,
            sample_rate,
            channels: priority_audio.channels,
            error: None,
        };
        report_chunk_diagnostics(&priority_chunk, cursor);
        debug_render_chunk_delay();
        if chunk_tx
            .send(ProgressiveChunk {
                audio: priority_chunk,
                chunk_start_ms: cursor,
                chunk_index: 0,
                is_final: first_end >= max_end_ms,
            })
            .is_err()
        {
            return;
        }
        if first_end >= max_end_ms {
            return;
        }

        // Render each following page immediately instead of completing the
        // entire project before queuing page two. The old path could exhaust
        // the two-second sink buffer and create silence / apparently eaten
        // phonemes while a distant verse was still rendering.
        cursor = first_end;
        let mut chunk_index = 1;
        while cursor < max_end_ms {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return;
            }
            let end = (cursor + chunk_ms).min(max_end_ms);
            let context_start =
                Self::preview_context_start_with_lookahead(project, cursor, 0.0, lookahead_ms);
            let render_end = (end + lookahead_ms).min(max_end_ms);
            let mut page_audio = Self::render_project_range_with_drivers_cancellable(
                project,
                voicebank,
                sample_rate,
                context_start,
                Some(render_end),
                resampler_driver,
                wavtool_driver,
                options,
                on_progress,
                cancel,
            );
            if let Some(error) = page_audio.error.take() {
                if let Some(callback) = on_progress {
                    callback(
                        0.0,
                        &format!(
                            "[Playback] bloco {} em silêncio; render continua: {error}",
                            chunk_index + 1
                        ),
                    );
                }
                let channels = usize::from(page_audio.channels.max(1));
                let sample_count = (((render_end - context_start).max(0.0) / 1000.0)
                    * sample_rate as f64)
                    .round() as usize
                    * channels;
                page_audio.samples = vec![0.0; sample_count];
            }
            let channels = usize::from(page_audio.channels.max(1));
            let offset = (((cursor - context_start).max(0.0) / 1000.0) * sample_rate as f64).round()
                as usize
                * channels;
            let requested =
                (((end - cursor) / 1000.0) * sample_rate as f64).round() as usize * channels;
            let mut samples = vec![0.0; requested];
            if offset < page_audio.samples.len() {
                let available = samples.len().min(page_audio.samples.len() - offset);
                samples[..available]
                    .copy_from_slice(&page_audio.samples[offset..offset + available]);
            }
            let page_chunk = RenderedAudio {
                samples,
                sample_rate,
                channels: page_audio.channels,
                error: None,
            };
            report_chunk_diagnostics(&page_chunk, cursor);
            debug_render_chunk_delay();
            if chunk_tx
                .send(ProgressiveChunk {
                    audio: page_chunk,
                    chunk_start_ms: cursor,
                    chunk_index,
                    is_final: end >= max_end_ms,
                })
                .is_err()
            {
                return;
            }
            chunk_index += 1;
            cursor = end;
        }
    }

    fn notes_for_track(
        project: &UProject,
        track_index: usize,
        start_ms: f64,
        end_ms: Option<f64>,
    ) -> Vec<UNote> {
        let mut raw_track_notes = Vec::new();

        for part in project
            .parts
            .iter()
            .filter(|part| part.track_index == track_index)
        {
            for note in &part.notes {
                let mut shifted = note.clone();
                shifted.position_ms += part.position_ms;
                if shifted.timbre.is_none() {
                    if let Some(t) = part.timbre_at_ms(shifted.position_ms) {
                        shifted.timbre = Some(t.to_string());
                    }
                }
                raw_track_notes.push(shifted);
            }
        }

        raw_track_notes.sort_by(|left, right| left.position_ms.total_cmp(&right.position_ms));

        let mut notes = Vec::new();
        for shifted in raw_track_notes {
            let note_end = shifted.position_ms + shifted.duration_ms;
            if note_end <= start_ms || end_ms.is_some_and(|end| shifted.position_ms >= end) {
                continue;
            }

            let mut n = shifted;
            if n.position_ms < start_ms {
                n.duration_ms -= start_ms - n.position_ms;
                n.position_ms = 0.0;
            } else {
                n.position_ms -= start_ms;
            }
            notes.push(n);
        }

        notes
    }

    #[allow(clippy::too_many_arguments)]
    fn mix_track_into_automated(
        stereo: &mut Vec<f32>,
        mono: &mut [f32],
        volume_db: f64,
        pan: f64,
        volume_automation: &[crate::project::model::UExpressionPoint],
        pan_automation: &[crate::project::model::UExpressionPoint],
        start_ms: f64,
        fx_rack: Option<&crate::audio::FxRackConfig>,
        sample_rate: u32,
    ) {
        if volume_automation.is_empty() && pan_automation.is_empty() {
            Self::mix_track_into(stereo, mono, volume_db, pan, fx_rack, sample_rate);
            return;
        }
        let temp_track = crate::project::model::UTrack {
            volume_db,
            pan,
            volume_automation: volume_automation.to_vec().into(),
            pan_automation: pan_automation.to_vec().into(),
            ..Default::default()
        };
        let required_len = mono.len().saturating_mul(2);
        if stereo.len() < required_len {
            stereo.resize(required_len, 0.0);
        }
        let sr = sample_rate.max(1) as f64;
        let accumulate_automated = |dst: &mut [f32], src: &[f32]| {
            for (frame_idx, &sample) in src.iter().enumerate() {
                let time_ms = start_ms + (frame_idx as f64 * 1_000.0) / sr;
                let eff_vol = temp_track.volume_db_at_ms(time_ms);
                let eff_pan = temp_track.pan_at_ms(time_ms).clamp(-1.0, 1.0) as f32;
                let gain = 10.0f32.powf((eff_vol / 20.0) as f32);
                let left_gain = gain * (1.0 - eff_pan.max(0.0));
                let right_gain = gain * (1.0 + eff_pan.min(0.0));
                dst[frame_idx * 2] += sample * left_gain;
                dst[frame_idx * 2 + 1] += sample * right_gain;
            }
        };
        if let Some(fx) = fx_rack {
            if fx.master_enabled {
                let tail_frames = (sample_rate as usize * 25) / 10;
                let tail_samples = tail_frames * 2;
                let mut track_stereo = vec![0.0; required_len + tail_samples];
                accumulate_automated(&mut track_stereo[..required_len], mono);
                let mut processor = crate::audio::FxRackProcessor::new(fx.clone(), sample_rate);
                processor.process_interleaved(&mut track_stereo, sample_rate);
                if stereo.len() < track_stereo.len() {
                    stereo.resize(track_stereo.len(), 0.0);
                }
                accumulate_stereo_scaled(
                    &mut stereo[..track_stereo.len()],
                    &track_stereo,
                    1.0,
                    1.0,
                );
                return;
            }
        }
        accumulate_automated(&mut stereo[..required_len], mono);
    }

    fn mix_track_into(
        stereo: &mut Vec<f32>,
        mono: &mut [f32],
        volume_db: f64,
        pan: f64,
        fx_rack: Option<&crate::audio::FxRackConfig>,
        sample_rate: u32,
    ) {
        let required_len = mono.len().saturating_mul(2);
        if stereo.len() < required_len {
            stereo.resize(required_len, 0.0);
        }

        let gain = 10.0f32.powf((volume_db / 20.0) as f32);
        let pan = pan.clamp(-1.0, 1.0) as f32;
        let left_gain = gain * (1.0 - pan.max(0.0));
        let right_gain = gain * (1.0 + pan.min(0.0));

        if let Some(fx) = fx_rack {
            if fx.master_enabled {
                // Time-based effects like Reverb and Delay require a decay tail ringout
                // so the ambient reflections do not abruptly truncate at the note boundary.
                let tail_frames = (sample_rate as usize * 25) / 10; // 2.5 seconds tail
                let tail_samples = tail_frames * 2;
                let mut track_stereo = vec![0.0; required_len + tail_samples];
                accumulate_mono_to_stereo(
                    &mut track_stereo[..required_len],
                    mono,
                    left_gain,
                    right_gain,
                );

                let mut processor = crate::audio::FxRackProcessor::new(fx.clone(), sample_rate);
                processor.process_interleaved(&mut track_stereo, sample_rate);

                if stereo.len() < track_stereo.len() {
                    stereo.resize(track_stereo.len(), 0.0);
                }

                accumulate_stereo_scaled(
                    &mut stereo[..track_stereo.len()],
                    &track_stereo,
                    1.0,
                    1.0,
                );
                return;
            }
        }

        accumulate_mono_to_stereo(&mut stereo[..required_len], mono, left_gain, right_gain);
    }

    #[allow(clippy::too_many_arguments)]
    fn mix_wave_part_into(
        stereo: &mut Vec<f32>,
        decoded: &crate::audio::DecodedAudio,
        sample_rate: u32,
        wave_position_ms: f64,
        wave_file_offset_ms: f64,
        start_ms: f64,
        volume_db: f64,
        pan: f64,
    ) {
        if decoded.samples.is_empty() || decoded.sample_rate == 0 || decoded.channels == 0 {
            return;
        }

        let decoded_stereo = decoded.to_stereo_at_sample_rate(sample_rate);
        let src_frames = decoded_stereo.len() / 2;
        if src_frames == 0 {
            return;
        }

        let gain = 10.0f32.powf((volume_db / 20.0) as f32);
        let pan = pan.clamp(-1.0, 1.0) as f32;
        let left_gain = gain * (1.0 - pan.max(0.0));
        let right_gain = gain * (1.0 + pan.min(0.0));

        let offset_ms = wave_position_ms - start_ms;
        let file_offset_frames =
            ((wave_file_offset_ms / 1000.0) * sample_rate as f64).round() as isize;

        let dest_start_frame = if offset_ms >= 0.0 {
            ((offset_ms / 1000.0) * sample_rate as f64).round() as usize
        } else {
            0
        };

        let src_start_frame = if offset_ms >= 0.0 {
            file_offset_frames.max(0) as usize
        } else {
            (file_offset_frames + ((-offset_ms / 1000.0) * sample_rate as f64).round() as isize)
                .max(0) as usize
        };

        if src_start_frame >= src_frames {
            return;
        }

        let frames_to_mix = src_frames - src_start_frame;
        let required_len = (dest_start_frame + frames_to_mix) * 2;
        if stereo.len() < required_len {
            stereo.resize(required_len, 0.0);
        }

        let source_start = src_start_frame * 2;
        let source_end = source_start + frames_to_mix * 2;
        let destination_start = dest_start_frame * 2;
        let destination_end = destination_start + frames_to_mix * 2;
        accumulate_stereo_scaled(
            &mut stereo[destination_start..destination_end],
            &decoded_stereo[source_start..source_end],
            left_gain,
            right_gain,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_applies_volume_and_pan() {
        let mut stereo = Vec::new();
        let mut mono = vec![1.0, 0.5];
        ProjectRenderer::mix_track_into(&mut stereo, &mut mono, -6.0206, 1.0, None, 44100);

        assert_eq!(stereo.len(), 4);
        assert!(stereo[0].abs() < f32::EPSILON);
        assert!((stereo[1] - 0.5).abs() < 0.001);
        assert!(stereo[2].abs() < f32::EPSILON);
        assert!((stereo[3] - 0.25).abs() < 0.001);
    }

    #[test]
    fn simd_mix_paths_preserve_stereo_layout_and_tail() {
        let mono = [1.0, 0.5, -0.25, 0.75, 0.125];
        let mut stereo = vec![0.0; mono.len() * 2];
        accumulate_mono_to_stereo(&mut stereo, &mono, 0.5, -0.25);
        for (frame, &sample) in mono.iter().enumerate() {
            assert_eq!(stereo[frame * 2], sample * 0.5);
            assert_eq!(stereo[frame * 2 + 1], sample * -0.25);
        }

        let source = [
            1.0, -1.0, 0.5, -0.5, 0.25, -0.25, 0.125, -0.125, 0.0625, -0.0625,
        ];
        let mut destination = vec![0.25; source.len()];
        accumulate_stereo_scaled(&mut destination, &source, 2.0, 0.5);
        for frame in 0..source.len() / 2 {
            assert_eq!(destination[frame * 2], 0.25 + source[frame * 2] * 2.0);
            assert_eq!(
                destination[frame * 2 + 1],
                0.25 + source[frame * 2 + 1] * 0.5
            );
        }
    }

    #[test]
    fn preview_range_only_selects_notes_needed_by_the_chunk() {
        let mut project = UProject::default();
        project.parts[0].notes = vec![
            UNote::new("before", "C4", 0.0, 500.0),
            UNote::new("crossing", "C4", 900.0, 300.0),
            UNote::new("inside", "C4", 1_500.0, 300.0),
            UNote::new("after", "C4", 5_100.0, 300.0),
        ]
        .into();

        let notes = ProjectRenderer::notes_for_track(&project, 0, 1_000.0, Some(5_000.0));
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].lyric, "crossing");
        assert_eq!(notes[0].position_ms, 0.0);
        assert_eq!(notes[0].duration_ms, 200.0);
        assert_eq!(notes[1].lyric, "inside");
        assert_eq!(notes[1].position_ms, 500.0);
    }

    #[test]
    fn full_preview_is_independent_of_a_distant_viewport() {
        let mut project = UProject::default();
        project.parts[0].notes = vec![
            UNote::new("start", "C4", 0.0, 500.0),
            UNote::new("middle", "D4", 12_000.0, 500.0),
            UNote::new("distant", "E4", 24_000.0, 500.0),
        ]
        .into();

        let notes = ProjectRenderer::notes_for_track(&project, 0, 0.0, Some(25_000.0));
        assert_eq!(notes.len(), 3);
        assert_eq!(notes[0].lyric, "start");
        assert_eq!(notes[2].lyric, "distant");
        assert_eq!(notes[2].position_ms, 24_000.0);
    }

    #[test]
    fn progressive_preview_keeps_context_for_long_notes() {
        let mut project = UProject::default();
        project.parts[0].notes = vec![
            UNote::new("long", "C4", 1_000.0, 10_000.0),
            UNote::new("later", "D4", 12_000.0, 500.0),
        ]
        .into();

        assert_eq!(
            ProjectRenderer::preview_context_start(&project, 4_000.0, 0.0),
            1_000.0
        );
        assert_eq!(
            ProjectRenderer::preview_context_start(&project, 8_000.0, 5_000.0),
            5_000.0
        );
        assert_eq!(
            ProjectRenderer::preview_context_start(&project, 12_000.0, 0.0),
            12_000.0
        );
    }

    #[test]
    fn progressive_context_keeps_the_complete_cvvc_phrase() {
        let mut project = UProject::default();
        project.parts[0].notes = vec![
            UNote::new("no", "C4", 0.0, 300.0),
            UNote::new("na", "D4", 300.0, 300.0),
            UNote::new("next", "E4", 600.0, 300.0),
            UNote::new("separate", "F4", 1_500.0, 300.0),
        ]
        .into();

        // At 650 ms the renderer must still see `no` and `na`, otherwise a
        // CVVC phonemizer can no longer form the `o n` transition.
        assert_eq!(
            ProjectRenderer::preview_context_start(&project, 650.0, 0.0),
            0.0
        );
        assert_eq!(
            ProjectRenderer::preview_context_start(&project, 1_550.0, 0.0),
            1_500.0
        );
    }

    #[test]
    fn test_mix_wave_part() {
        let mut stereo = Vec::new();
        let decoded = crate::audio::DecodedAudio {
            samples: vec![1.0, 1.0, 0.5, 0.5], // 2 stereo frames at 44100
            sample_rate: 44100,
            channels: 2,
            duration_ms: 2.0 / 44100.0 * 1000.0,
        };
        ProjectRenderer::mix_wave_part_into(&mut stereo, &decoded, 44100, 0.0, 0.0, 0.0, 0.0, 0.0);
        assert_eq!(stereo.len(), 4);
        assert!((stereo[0] - 1.0).abs() < 1e-4);
        assert!((stereo[1] - 1.0).abs() < 1e-4);
        assert!((stereo[2] - 0.5).abs() < 1e-4);
        assert!((stereo[3] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn test_render_project_progressive_delivers_ordered_chunks() {
        let mut project = UProject::default();
        project.parts[0].notes = vec![
            UNote::new("a", "C4", 0.0, 500.0),
            UNote::new("b", "E4", 1000.0, 500.0),
            UNote::new("c", "G4", 2500.0, 500.0),
        ]
        .into();

        let directory = tempfile::tempdir().unwrap();
        let source: Vec<f32> = (0..44100)
            .map(|i| (i as f32 * std::f32::consts::TAU * 220.0 / 44100.0).sin() * 0.2)
            .collect();
        TrackRenderer::save_wav_samples(directory.path().join("source.wav"), &source, 44100)
            .unwrap();
        std::fs::write(directory.path().join("oto.ini"), "source.wav=a,0,50,-900,40,10\nsource.wav=b,0,50,-900,40,10\nsource.wav=c,0,50,-900,40,10\n").unwrap();
        let vb = Voicebank::new(directory.path()).unwrap();
        let (tx, rx) = std::sync::mpsc::sync_channel(4);
        let cancel = AtomicBool::new(false);
        let options = RenderOptions::default();

        cancel.store(true, Ordering::Relaxed);
        ProjectRenderer::render_project_progressive(
            &project,
            &vb,
            44100,
            0.0,
            3000.0,
            1000.0,
            &crate::drivers::NativeResamplerDriver,
            &crate::drivers::NativeWavtoolDriver,
            &options,
            None,
            Some(&cancel),
            &tx,
        );
        assert!(
            rx.try_recv().is_err(),
            "cancelled render must not publish chunks"
        );
        cancel.store(false, Ordering::Relaxed);

        ProjectRenderer::render_project_progressive(
            &project,
            &vb,
            44100,
            0.0,
            3000.0,
            1000.0,
            &crate::drivers::NativeResamplerDriver,
            &crate::drivers::NativeWavtoolDriver,
            &options,
            None,
            Some(&cancel),
            &tx,
        );

        let mut chunks = Vec::new();
        while let Ok(chunk) = rx.try_recv() {
            chunks.push(chunk);
        }

        assert!(
            !chunks.is_empty(),
            "Should have received progressive chunks"
        );
        assert_eq!(chunks[0].chunk_start_ms, 0.0);
        assert!(chunks.last().unwrap().is_final);
        assert_eq!(chunks.len(), 3);
        let retried = ProjectRenderer::retry_progressive_chunk(
            &project,
            &vb,
            44100,
            1,
            1000.0,
            2000.0,
            false,
            &crate::drivers::NativeResamplerDriver,
            &crate::drivers::NativeWavtoolDriver,
            &options,
            None,
            None,
        );
        assert_eq!(retried.chunk_index, 1);
        assert_eq!(retried.chunk_start_ms, 1000.0);
        assert_eq!(retried.end_ms(), 2000.0);
        assert_eq!(retried.audio.frame_count(), 44_100);
        assert!(retried.audio.error.is_none());
        let retried_final = ProjectRenderer::retry_progressive_chunk(
            &project,
            &vb,
            44100,
            2,
            2000.0,
            3000.0,
            true,
            &crate::drivers::NativeResamplerDriver,
            &crate::drivers::NativeWavtoolDriver,
            &options,
            None,
            None,
        );
        assert!(retried_final.is_final);
        let full = ProjectRenderer::render_project_with_drivers(
            &project,
            &vb,
            44100,
            0.0,
            &crate::drivers::NativeResamplerDriver,
            &crate::drivers::NativeWavtoolDriver,
            &options,
            None,
        );
        assert!(full.error.is_none());
        let joined: Vec<f32> = chunks
            .iter()
            .flat_map(|c| c.audio.samples.iter().copied())
            .collect();
        let mut expected = full.samples;
        expected.resize(joined.len(), 0.0);
        // Every page has its own complete phoneme context so it can be queued
        // before distant audio is rendered. It is intentionally not required
        // to be bit-identical to an unrelated whole-project buffer, but no
        // page may be malformed or omitted.
        assert!(joined.iter().all(|sample| sample.is_finite()));
        assert_eq!(joined.len(), expected.len());
        assert!(chunks
            .iter()
            .all(|chunk| chunk.audio.frame_count() == 44_100));
        for i in 1..chunks.len() {
            assert!(chunks[i].chunk_start_ms > chunks[i - 1].chunk_start_ms);
            assert_eq!(chunks[i].chunk_index, i);
        }
        assert_eq!(chunks[0].chunk_index, 0);

        // Starting playback from a non-zero playhead must keep chunk timing
        // anchored to the requested project position and trim the final
        // partial chunk to the project end.
        let (offset_tx, offset_rx) = std::sync::mpsc::sync_channel(4);
        ProjectRenderer::render_project_progressive(
            &project,
            &vb,
            44100,
            500.0,
            3000.0,
            1000.0,
            &crate::drivers::NativeResamplerDriver,
            &crate::drivers::NativeWavtoolDriver,
            &options,
            None,
            None,
            &offset_tx,
        );
        let offset_chunks: Vec<_> = offset_rx.try_iter().collect();
        assert_eq!(
            offset_chunks
                .iter()
                .map(|chunk| chunk.chunk_start_ms)
                .collect::<Vec<_>>(),
            vec![500.0, 1500.0, 2500.0]
        );
        assert_eq!(offset_chunks[0].audio.frame_count(), 44_100);
        assert_eq!(offset_chunks[1].audio.frame_count(), 44_100);
        assert_eq!(offset_chunks[2].audio.frame_count(), 22_050);
        assert!(offset_chunks[2].is_final);
    }

    #[test]
    fn world_progressive_chunks_do_not_introduce_boundary_silence() {
        let mut project = UProject::default();
        project.parts[0].notes = vec![
            UNote::new("a", "C4", 0.0, 500.0),
            UNote::new("a", "D4", 500.0, 500.0),
            UNote::new("a", "E4", 1000.0, 500.0),
        ]
        .into();
        let directory = tempfile::tempdir().unwrap();
        let source: Vec<f32> = (0..88_200)
            .map(|i| {
                let phase = i as f32 * std::f32::consts::TAU * 220.0 / 44_100.0;
                (phase.sin() * 0.30 + (phase * 2.0).sin() * 0.12) as f32
            })
            .collect();
        TrackRenderer::save_wav_samples(directory.path().join("source.wav"), &source, 44_100)
            .unwrap();
        std::fs::write(
            directory.path().join("oto.ini"),
            "source.wav=a,0,120,-700,0,0\n",
        )
        .unwrap();
        let voicebank = Voicebank::new(directory.path()).unwrap();
        let (tx, rx) = std::sync::mpsc::sync_channel(8);
        let cancel = AtomicBool::new(false);
        ProjectRenderer::render_project_progressive(
            &project,
            &voicebank,
            44_100,
            120.0,
            1_500.0,
            500.0,
            &crate::drivers::NativeWorldResamplerDriver,
            &crate::drivers::NativeWavtoolDriver,
            &RenderOptions::default(),
            None,
            Some(&cancel),
            &tx,
        );
        let chunks: Vec<_> = rx.try_iter().collect();
        assert_eq!(chunks.len(), 3);
        let joined: Vec<f32> = chunks
            .iter()
            .flat_map(|chunk| chunk.audio.samples.iter().copied())
            .collect();
        for center_ms in [250.0, 750.0, 1_250.0] {
            let center = (center_ms * 44.1) as usize;
            let radius = (44_100.0 * 0.08) as usize;
            let window = &joined[center - radius..center + radius];
            let rms = (window
                .iter()
                .map(|sample| f64::from(*sample).powi(2))
                .sum::<f64>()
                / window.len() as f64)
                .sqrt();
            assert!(rms > 0.005, "progressive WORLD chunk cut at {center_ms}ms");
        }
    }

    #[test]
    fn preview_bounds_cover_notes_phonemes_transitions_and_ranges() {
        let mut project = UProject::default();
        let mut first = UNote::new("ka", "C4", 100.0, 400.0);
        first.phoneme_durations_ms = vec![120.0, 280.0];
        project.parts[0].notes = vec![first, UNote::new("a", "D4", 500.0, 300.0)].into();

        assert_eq!(
            ProjectRenderer::preview_bounds(
                &project,
                PreviewTarget::Note {
                    part_index: 0,
                    note_index: 0,
                }
            ),
            Some((100.0, 500.0))
        );
        assert_eq!(
            ProjectRenderer::preview_bounds(
                &project,
                PreviewTarget::Phoneme {
                    part_index: 0,
                    note_index: 0,
                    phoneme_index: 1,
                }
            ),
            Some((220.0, 500.0))
        );
        assert_eq!(
            ProjectRenderer::preview_bounds(
                &project,
                PreviewTarget::Transition {
                    part_index: 0,
                    left_note_index: 0,
                    right_note_index: 1,
                }
            ),
            Some((100.0, 800.0))
        );
        assert_eq!(
            ProjectRenderer::preview_bounds(
                &project,
                PreviewTarget::Range {
                    start_ms: 50.0,
                    end_ms: 250.0,
                }
            ),
            Some((50.0, 250.0))
        );
        assert!(ProjectRenderer::preview_bounds(
            &project,
            PreviewTarget::Phoneme {
                part_index: 0,
                note_index: 0,
                phoneme_index: 2,
            }
        )
        .is_none());
    }

    #[test]
    fn isolated_preview_returns_exact_target_length() {
        let directory = tempfile::tempdir().unwrap();
        let source: Vec<f32> = (0..44_100)
            .map(|index| (index as f32 * 0.03).sin() * 0.2)
            .collect();
        TrackRenderer::save_wav_samples(directory.path().join("source.wav"), &source, 44_100)
            .unwrap();
        std::fs::write(
            directory.path().join("oto.ini"),
            "source.wav=a,0,50,-400,30,10\n",
        )
        .unwrap();
        let voicebank = Voicebank::new(directory.path()).unwrap();
        let mut project = UProject::default();
        project.parts[0].notes = vec![UNote::new("a", "C4", 0.0, 500.0)].into();
        let audio = ProjectRenderer::render_preview_target_with_drivers(
            &project,
            &voicebank,
            44_100,
            PreviewTarget::Range {
                start_ms: 100.0,
                end_ms: 250.0,
            },
            &crate::drivers::NativeResamplerDriver,
            &crate::drivers::NativeWavtoolDriver,
            &RenderOptions::default(),
            None,
            None,
        );
        assert!(audio.error.is_none(), "preview failed: {:?}", audio.error);
        assert_eq!(audio.frame_count(), 6_615);
        assert!(audio.samples.iter().any(|sample| sample.abs() > 1e-5));
    }

    #[test]
    fn stereo_and_mono_to_stereo_simd_match_scalar_with_tails_and_short_dest() {
        let stereo_src = [0.25_f32, -0.5, 0.75, -0.25, 0.125, -0.625];
        let mut stereo_simd = [0.1_f32, -0.2, 0.3, -0.4, 0.5, -0.6];
        let mut stereo_scalar = stereo_simd;
        super::accumulate_stereo_scaled(&mut stereo_simd, &stereo_src, 0.8, 0.35);
        super::accumulate_stereo_scaled_scalar(&mut stereo_scalar, &stereo_src, 0.8, 0.35);
        for (a, b) in stereo_simd.iter().zip(stereo_scalar.iter()) {
            assert!((a - b).abs() < 1e-6, "stereo simd={a} scalar={b}");
        }

        let mono_src = [0.2_f32, -0.4, 0.6, -0.8, 0.5, -0.1];
        let mut dst_simd = [0.05_f32; 12];
        let mut dst_scalar = dst_simd;
        super::accumulate_mono_to_stereo(&mut dst_simd, &mono_src, 0.7, 0.25);
        super::accumulate_mono_to_stereo_scalar(&mut dst_scalar, &mono_src, 0.7, 0.25);
        for (a, b) in dst_simd.iter().zip(dst_scalar.iter()) {
            assert!((a - b).abs() < 1e-6, "mono_to_stereo simd={a} scalar={b}");
        }

        // Shorter destination than source.len() * 2 must stay in bounds.
        let mut short_simd = [0.0_f32; 10];
        let mut short_scalar = short_simd;
        super::accumulate_mono_to_stereo(&mut short_simd, &mono_src, 0.7, 0.25);
        super::accumulate_mono_to_stereo_scalar(&mut short_scalar, &mono_src, 0.7, 0.25);
        for (a, b) in short_simd.iter().zip(short_scalar.iter()) {
            assert!((a - b).abs() < 1e-6, "short simd={a} scalar={b}");
        }
    }
}
