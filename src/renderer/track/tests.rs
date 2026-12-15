use super::{quantized_render_duration_ms, ResamplerSlots, TrackRenderer};
use crate::drivers::{
    GalapagosWavtoolDriver, NativeResamplerDriver, NativeWavtoolDriver, NativeWorldResamplerDriver,
    WavtoolArgs, WavtoolDriver,
};
use crate::dsp::envelope::UtauEnvelope;
use crate::oto::Voicebank;
use crate::phonemizer::PhonemizerMode;
use crate::project::model::UNote;
use crate::renderer::{diagnostics::window_rms, RenderOptions};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn render_duration_quantization_does_not_add_an_extra_bucket_at_exact_boundaries() {
    assert_eq!(quantized_render_duration_ms(800.0), 800.0);
    assert_eq!(quantized_render_duration_ms(800.1), 850.0);
    assert_eq!(quantized_render_duration_ms(1.0), 50.0);
}

#[test]
fn resampler_instances_cap_concurrent_synthesis() {
    let slots = Arc::new(ResamplerSlots::new(2));
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));

    std::thread::scope(|scope| {
        for _ in 0..8 {
            let slots = Arc::clone(&slots);
            let active = Arc::clone(&active);
            let peak = Arc::clone(&peak);
            scope.spawn(move || {
                let _slot = slots.acquire(None).unwrap();
                let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(now, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(5));
                active.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });

    assert_eq!(peak.load(Ordering::SeqCst), 2);
}

#[test]
fn unavailable_phonemes_are_silent_without_muting_valid_notes() {
    for (lyric, oto, broken_wav) in [
        ("missing_alias", "", false),
        (
            "missing_sample",
            "missing.wav=missing_sample,0,0,-500,0,0\n",
            false,
        ),
        (
            "broken_sample",
            "broken.wav=broken_sample,0,0,-500,0,0\n",
            true,
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let source: Vec<f32> = (0..44100)
            .map(|i| (i as f32 * std::f32::consts::TAU * 261.63 / 44100.0).sin() * 0.2)
            .collect();
        TrackRenderer::save_wav_samples(directory.path().join("valid.wav"), &source, 44100)
            .unwrap();
        std::fs::write(
            directory.path().join("oto.ini"),
            format!("valid.wav=valid,0,50,-800,0,0\n{oto}"),
        )
        .unwrap();
        if broken_wav {
            std::fs::write(directory.path().join("broken.wav"), b"not a WAV").unwrap();
        }
        let voicebank = Voicebank::new(directory.path()).unwrap();
        let options = RenderOptions {
            phonemizer_mode: PhonemizerMode::BasicCV,
            preview_skip_failed_phones: true,
            ..Default::default()
        };
        let warnings = std::sync::Mutex::new(Vec::new());
        let log = |_: f32, message: &str| warnings.lock().unwrap().push(message.to_owned());
        let invalid = UNote::new(lyric, "C4", 0.0, 500.0);
        let render = |notes: &[UNote]| {
            TrackRenderer::try_render_track_with_progress_cancellable(
                notes,
                &voicebank,
                44100,
                120.0,
                &NativeResamplerDriver,
                &NativeWavtoolDriver,
                Some(&options),
                Some(&log),
                None,
            )
            .unwrap()
        };
        let silent = render(std::slice::from_ref(&invalid));
        assert!(!silent.is_empty());
        assert!(silent.iter().all(|sample| *sample == 0.0), "{lyric}");
        let mixed = render(&[invalid, UNote::new("valid", "C4", 1500.0, 500.0)]);
        assert!(
            mixed[..44100].iter().all(|sample| *sample == 0.0),
            "{lyric}"
        );
        assert!(
            mixed[66150..88200.min(mixed.len())]
                .iter()
                .any(|sample| sample.abs() > 0.01),
            "valid note was muted"
        );
        assert!(mixed.iter().all(|sample| sample.is_finite()));
        assert!(warnings
            .lock()
            .unwrap()
            .iter()
            .any(|message| message.contains("silenciado") && message.contains(lyric)));
    }
}

#[test]
fn renders_a_space_separated_oto_alias_after_voicebank_classification() {
    let directory = tempfile::tempdir().unwrap();
    let source: Vec<f32> = (0..44100)
        .map(|i| (i as f32 * std::f32::consts::TAU * 261.63 / 44100.0).sin() * 0.2)
        .collect();
    TrackRenderer::save_wav_samples(directory.path().join("ka.wav"), &source, 44100).unwrap();
    std::fs::write(
        directory.path().join("oto.ini"),
        "ka.wav=k a,0,50,-800,0,0\n",
    )
    .unwrap();

    let voicebank = Voicebank::new(directory.path()).unwrap();
    assert_eq!(
        voicebank.find_mapped_entry("k a", "C4").unwrap().alias,
        "k a"
    );

    let note = UNote::new("k a", "C4", 0.0, 500.0);
    let rendered = TrackRenderer::try_render_track_with_progress_cancellable(
        &[note],
        &voicebank,
        44100,
        120.0,
        &NativeResamplerDriver,
        &NativeWavtoolDriver,
        Some(&RenderOptions::default()),
        None,
        None,
    )
    .unwrap();
    assert!(rendered.iter().any(|sample| sample.abs() > 0.001));
}

#[test]
fn reads_32_bit_pcm_without_sign_overflow() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("pcm32.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 44_100,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec).unwrap();
    writer.write_sample(i32::MAX).unwrap();
    writer.write_sample(i32::MIN).unwrap();
    writer.finalize().unwrap();

    let (samples, _) = TrackRenderer::load_wav_samples(path).unwrap();
    assert!(samples[0] > 0.99);
    assert!(samples[1] <= -1.0);
}

#[test]
fn converts_sample_rate_and_preserves_duration() {
    let input = vec![0.0; 44_100];
    let output = TrackRenderer::convert_sample_rate(&input, 44_100, 48_000);
    assert_eq!(output.len(), 48_000);
}

#[test]
fn mixer_adds_pre_enveloped_segments_without_a_second_fade() {
    let mut track = vec![0.0; 10];
    for (index, sample) in track[5..10].iter_mut().enumerate() {
        *sample = 1.0 - index as f32 / 4.0;
    }
    track.resize(15, 0.0);
    let mut next = vec![1.0; 10];
    for (index, sample) in next[..5].iter_mut().enumerate() {
        *sample = index as f32 / 4.0;
    }

    let end = TrackRenderer::mix_phase_aligned(&mut track, &next, 5, 10, 0, 261.63, 44_100);

    assert_eq!(end, 15);
    assert!((track[5] - 1.0).abs() < 1e-6);
    assert!((track[9] - 1.0).abs() < 1e-6);
    assert!(track[5..10].iter().all(|sample| *sample <= 1.000_001));
    assert!(track[5..10].windows(2).all(|pair| {
        let jump = (pair[1] - pair[0]).abs();
        jump < 1e-5
    }));
}

#[test]
fn resolved_negative_correction_trims_source_at_track_origin() {
    let mut track = vec![0.0; 8];
    let incoming: Vec<_> = (1..=8).map(|value| value as f32).collect();

    let mixed = TrackRenderer::mix_with_resolved_correction(&mut track, &incoming, 1, 0, -3);

    assert_eq!(mixed.correction_samples, -3);
    assert_eq!(mixed.source_trim_samples, 2);
    assert_eq!(mixed.end_sample, 6);
    assert_eq!(&track[..6], &[3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
}

#[test]
fn galapagos_pcm_matches_openutau_linear_overlap_without_level_bump() {
    fn oracle_gain(time: f64, points: &[(f64, f64); 5]) -> f64 {
        if time <= points[0].0 {
            return points[0].1;
        }
        for pair in points.windows(2) {
            if time <= pair[1].0 {
                let width = pair[1].0 - pair[0].0;
                return if width <= 0.0 {
                    pair[0].1
                } else {
                    pair[0].1 + (pair[1].1 - pair[0].1) * (time - pair[0].0) / width
                };
            }
        }
        points[4].1
    }

    let previous_points = [
        (0.0, 1.0),
        (0.0, 1.0),
        (0.0, 1.0),
        (50.0, 1.0),
        (100.0, 0.0),
    ];
    let incoming_points = [
        (0.0, 0.0),
        (50.0, 1.0),
        (50.0, 1.0),
        (99.0, 1.0),
        (100.0, 0.0),
    ];
    let args = |points| WavtoolArgs {
        output_wav: std::path::PathBuf::new(),
        input_rendered_wav: std::path::PathBuf::new(),
        skip_over_ms: 0.0,
        duration_ms: 100.0,
        envelope: UtauEnvelope::default(),
        overlap_ms: 50.0,
        phoneme_envelope: points,
        sample_time_zero_ms: 0.0,
    };
    let driver = GalapagosWavtoolDriver;
    let mut previous = vec![1.0f32; 100];
    let mut incoming = vec![1.0f32; 100];
    driver
        .process_note(&mut previous, 1_000, &args(previous_points), None)
        .unwrap();
    driver
        .process_note(&mut incoming, 1_000, &args(incoming_points), None)
        .unwrap();

    let mut mixed = vec![0.0f32; 150];
    TrackRenderer::mix_with_resolved_correction(&mut mixed, &previous, 0, 0, 0);
    TrackRenderer::mix_with_resolved_correction(&mut mixed, &incoming, 50, 100, 0);

    for (index, &actual) in mixed.iter().enumerate() {
        let expected_previous = if index < 100 {
            oracle_gain(index as f64, &previous_points)
        } else {
            0.0
        };
        let expected_incoming = if (50..150).contains(&index) {
            oracle_gain((index - 50) as f64, &incoming_points)
        } else {
            0.0
        };
        let expected = (expected_previous + expected_incoming) as f32;
        assert!(
            (actual - expected).abs() < 1e-6,
            "OpenUtau PCM mismatch at {index}: expected {expected}, got {actual}"
        );
    }

    let rms = |samples: &[f32]| {
        (samples
            .iter()
            .map(|sample| f64::from(*sample).powi(2))
            .sum::<f64>()
            / samples.len() as f64)
            .sqrt()
    };
    let before = rms(&mixed[25..45]);
    let overlap = rms(&mixed[65..85]);
    let after = rms(&mixed[105..125]);
    for compared in [overlap, after] {
        let difference_db = 20.0 * (compared / before).log10().abs();
        assert!(
            difference_db < 1.0,
            "transition level changed by {difference_db:.3} dB"
        );
    }
}

#[test]
fn adjacent_notes_crossfade_smoothly_without_discontinuities() {
    let sample_rate = 44_100;
    let mut track = vec![0.0f32; 1_000];
    // Note 1: 0..600ms, fades out from 400..600ms (samples 400..600)
    for i in 0..600 {
        let gain = if i < 400 {
            1.0
        } else {
            (600 - i) as f32 / 200.0
        };
        let carrier = (i as f32 * std::f32::consts::TAU * 220.0 / sample_rate as f32).sin();
        track[i] = carrier * gain;
    }

    // Note 2: 500..1000ms with 100ms preutterance and 50ms overlap (starts at sample 400, fades in 400..600)
    let mut note2 = vec![0.0f32; 600];
    for i in 0..600 {
        let gain = if i < 200 { i as f32 / 200.0 } else { 1.0 };
        let carrier = (i as f32 * std::f32::consts::TAU * 220.0 / sample_rate as f32).sin();
        note2[i] = carrier * gain;
    }

    TrackRenderer::mix_phase_aligned(&mut track, &note2, 400, 600, 200, 220.0, sample_rate);

    // Verify that across the entire transition 400..600 there are no pops/spikes
    let max_jump = track[390..610]
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(
        max_jump < 0.15,
        "Discontinuity / pop detected at transition: max jump was {max_jump}"
    );
}

#[test]
fn oto_enveloped_vc_overlap_is_not_faded_twice() {
    // The wavtool has already made these gains complementary. Reapplying an
    // equal-power crossfade in the mixer made the middle of a VC transition
    // dip to ~0.707, which is heard as a chopped consonant boundary.
    let mut track = vec![0.0f32; 160];
    let mut incoming = vec![0.0f32; 100];
    for index in 0..100 {
        track[30 + index] = 1.0 - index as f32 / 100.0;
        incoming[index] = index as f32 / 100.0;
    }

    TrackRenderer::mix_phase_aligned(&mut track, &incoming, 30, 130, 100, 220.0, 44_100);

    for (index, sample) in track[30..130].iter().enumerate() {
        assert!(
            (sample - 1.0).abs() < 1e-5,
            "double fade caused a VC energy dip at sample {index}: {sample}"
        );
    }
}

#[test]
fn generated_vcv_fixture_has_no_silent_transition_hole() {
    let directory = tempfile::tempdir().unwrap();
    let source: Vec<f32> = (0..44100)
        .map(|i| (i as f32 * std::f32::consts::TAU * 220.0 / 44100.0).sin() * 0.2)
        .collect();
    for name in ["ka.wav", "ki.wav"] {
        TrackRenderer::save_wav_samples(directory.path().join(name), &source, 44100).unwrap();
    }
    std::fs::write(
        directory.path().join("oto.ini"),
        "ka.wav=- ka,10,300,-900,300,100\nki.wav=a ki,10,300,-900,300,100\n",
    )
    .unwrap();
    let voicebank = Voicebank::new(directory.path()).unwrap();
    let notes = vec![
        UNote::new("ka", "C4", 0.0, 500.0),
        UNote::new("ki", "D4", 500.0, 500.0),
    ];
    let options = RenderOptions {
        phonemizer_mode: PhonemizerMode::VCV,
        ..RenderOptions::default()
    };
    let audio = TrackRenderer::render_track_with_drivers(
        &notes,
        &voicebank,
        44_100,
        120.0,
        &NativeResamplerDriver,
        &GalapagosWavtoolDriver,
        Some(&options),
    );

    // With 300 ms preutterance and 100 ms overlap the VCV transition is
    // 200..300 ms. The previous bug positioned the next segment at 400 ms,
    // leaving this interval silent or ending it with a hard onset.
    for center_ms in [220.0, 250.0, 280.0] {
        let center = (center_ms * 44.1) as usize;
        let radius = 220usize;
        let window = &audio[center - radius..center + radius];
        let rms = (window
            .iter()
            .map(|sample| f64::from(*sample) * f64::from(*sample))
            .sum::<f64>()
            / window.len() as f64)
            .sqrt();
        assert!(
            rms > 0.005,
            "silent VCV transition at {center_ms} ms: {rms}"
        );
    }

    let boundary_rms: Vec<_> = [220.0, 250.0, 280.0]
        .into_iter()
        .map(|center_ms| {
            let center = (center_ms * 44.1) as usize;
            window_rms(&audio[center - 220..center + 220], 441, false)
        })
        .collect();
    let minimum = boundary_rms.iter().copied().fold(f32::INFINITY, f32::min);
    let maximum = boundary_rms.iter().copied().fold(0.0f32, f32::max);
    assert!(
        minimum > 0.005,
        "VCV boundary energy collapsed: {boundary_rms:?}"
    );
    assert!(
        maximum / minimum < 8.0,
        "VCV boundary energy changed abruptly: {boundary_rms:?}"
    );
}

#[test]
fn generated_cvvc_fixture_keeps_one_continuous_vc_to_cv_handoff() {
    let directory = tempfile::tempdir().unwrap();
    let sample_rate = 44_100;
    let source: Vec<f32> = (0..sample_rate)
        .map(|index| {
            let phase = index as f32 * std::f32::consts::TAU * 220.0 / sample_rate as f32;
            phase.sin() * 0.22 + (phase * 2.0).sin() * 0.06
        })
        .collect();
    for name in ["ka.wav", "as.wav", "sa.wav", "head-sa.wav", "asa.wav"] {
        TrackRenderer::save_wav_samples(directory.path().join(name), &source, sample_rate).unwrap();
    }
    std::fs::write(
        directory.path().join("oto.ini"),
        concat!(
            "ka.wav=- か,0,100,-700,40,20\n",
            "as.wav=a s,0,90,-300,50,25\n",
            "sa.wav=さ,0,100,-700,70,35\n",
            "head-sa.wav=- さ,0,300,-700,300,100\n",
            "asa.wav=a さ,0,180,-700,180,80\n",
        ),
    )
    .unwrap();
    let voicebank = Voicebank::new(directory.path()).unwrap();
    let notes = vec![
        UNote::new("か", "C4", 0.0, 400.0),
        UNote::new("さ", "D4", 400.0, 400.0),
    ];
    let options = RenderOptions {
        phonemizer_mode: PhonemizerMode::CVVC,
        ..RenderOptions::default()
    };
    let audio = TrackRenderer::render_track_with_drivers(
        &notes,
        &voicebank,
        sample_rate,
        120.0,
        &NativeResamplerDriver,
        &GalapagosWavtoolDriver,
        Some(&options),
    );

    let begin = (260.0 * sample_rate as f64 / 1000.0) as usize;
    let end = (470.0 * sample_rate as f64 / 1000.0) as usize;
    let transition = &audio[begin..end.min(audio.len())];
    let mut quiet_run = 0usize;
    let mut longest_quiet_run = 0usize;
    for sample in transition {
        if sample.abs() < 0.0005 {
            quiet_run += 1;
            longest_quiet_run = longest_quiet_run.max(quiet_run);
        } else {
            quiet_run = 0;
        }
    }
    assert!(
        longest_quiet_run < sample_rate as usize / 200,
        "CVVC handoff contains a silent/stuck gap of {longest_quiet_run} samples"
    );
    let max_jump = transition
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(max_jump < 0.20, "CVVC handoff clicks: max jump {max_jump}");
}

#[test]
fn world_full_track_fixture_has_no_internal_phoneme_cut() {
    let directory = tempfile::tempdir().unwrap();
    let sample_rate = 44_100;
    let source: Vec<f32> = (0..sample_rate * 2)
        .map(|i| {
            let phase = i as f32 * std::f32::consts::TAU * 220.0 / sample_rate as f32;
            (phase.sin() * 0.30 + (phase * 2.0).sin() * 0.12) as f32
        })
        .collect();
    TrackRenderer::save_wav_samples(directory.path().join("a.wav"), &source, sample_rate).unwrap();
    std::fs::write(directory.path().join("oto.ini"), "a.wav=a,0,120,-700,0,0\n").unwrap();
    let voicebank = Voicebank::new(directory.path()).unwrap();
    let notes = vec![
        UNote::new("a", "C4", 0.0, 500.0),
        UNote::new("a", "D4", 500.0, 500.0),
        UNote::new("a", "E4", 1000.0, 500.0),
    ];
    let audio = TrackRenderer::render_track_with_drivers(
        &notes,
        &voicebank,
        sample_rate,
        120.0,
        &NativeWorldResamplerDriver,
        &NativeWavtoolDriver,
        None,
    );

    let converged_audio = TrackRenderer::render_track_with_drivers(
        &notes,
        &voicebank,
        sample_rate,
        120.0,
        &NativeWorldResamplerDriver,
        &GalapagosWavtoolDriver,
        None,
    );

    let mut run = 0usize;
    let mut longest = 0usize;
    for sample in &audio {
        if sample.abs() < 0.001 {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    assert!(audio.iter().any(|sample| sample.abs() > 0.01));
    assert!(
        longest < sample_rate as usize / 100,
        "internal cut: {longest} samples"
    );
    for center_ms in [250.0, 750.0, 1_250.0] {
        let center = (center_ms * sample_rate as f64 / 1000.0) as usize;
        let radius = (sample_rate as f64 * 0.08) as usize;
        let window = &audio[center.saturating_sub(radius)..(center + radius).min(audio.len())];
        let rms = (window
            .iter()
            .map(|sample| f64::from(*sample).powi(2))
            .sum::<f64>()
            / window.len().max(1) as f64)
            .sqrt();
        assert!(
            rms > 0.005,
            "WORLD note body was cut at {center_ms}ms: rms={rms}"
        );

        let converged_window = &converged_audio
            [center.saturating_sub(radius)..(center + radius).min(converged_audio.len())];
        let converged_rms = (converged_window
            .iter()
            .map(|sample| f64::from(*sample).powi(2))
            .sum::<f64>()
            / converged_window.len().max(1) as f64)
            .sqrt();
        assert!(
            converged_rms > 0.005,
            "converged WORLD note body was cut at {center_ms}ms: rms={converged_rms}"
        );
    }
}

#[test]
fn chromatic_tuning_survives_phrase_mixing_and_sample_rate_conversion() {
    let directory = tempfile::tempdir().unwrap();
    let source_rate = 44_100;
    let mut noise = 17_u32;
    let source: Vec<f32> = (0..source_rate)
        .map(|i| {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let phase = i as f64 * std::f64::consts::TAU * 220.0 / source_rate as f64;
            let voiced: f64 = (1..=20).map(|h| (phase * h as f64).sin() / h as f64).sum();
            (voiced * 0.12 + (noise as f64 / u32::MAX as f64 - 0.5) * 0.006) as f32
        })
        .collect();
    TrackRenderer::save_wav_samples(directory.path().join("a.wav"), &source, source_rate).unwrap();
    std::fs::write(
        directory.path().join("oto.ini"),
        "a.wav=a,0,120,-700,80,30\n",
    )
    .unwrap();
    let bank = Voicebank::new(directory.path()).unwrap();
    let notes: Vec<_> = (48..=72)
        .enumerate()
        .map(|(index, midi)| {
            UNote::new(
                "a",
                &crate::dsp::pitch::midi_to_note_name(midi),
                index as f64 * 400.0,
                400.0,
            )
        })
        .collect();
    for rate in [44_100, 48_000] {
        let audio = TrackRenderer::render_track_with_drivers(
            &notes,
            &bank,
            rate,
            120.0,
            &NativeWorldResamplerDriver,
            &GalapagosWavtoolDriver,
            None,
        );
        let mut maximum_cents: f64 = 0.0;
        for note in &notes {
            let expected = crate::dsp::pitch::midi_to_freq(note.midi_key() as f64);
            let start = ((note.position_ms + 180.0) * rate as f64 / 1000.0) as usize;
            let count = (rate as f64 * 0.12) as usize;
            let low = (rate as f64 / expected / 1.15) as usize;
            let high = (rate as f64 / expected * 1.15) as usize;
            assert!(start + count + high + 1 < audio.len());
            let correlation = |lag: usize| {
                let (mut xy, mut xx, mut yy) = (0.0, 0.0, 0.0);
                for index in start..start + count {
                    let x = audio[index] as f64;
                    let y = audio[index + lag] as f64;
                    xy += x * y;
                    xx += x * x;
                    yy += y * y;
                }
                xy / (xx * yy).max(1e-30).sqrt()
            };
            let peak = (low..=high)
                .max_by(|&a, &b| correlation(a).total_cmp(&correlation(b)))
                .unwrap();
            assert!(
                peak > low && peak < high,
                "{} at {rate} Hz: pitch outside search range",
                note.pitch
            );
            let (a, b, c) = (
                correlation(peak - 1),
                correlation(peak),
                correlation(peak + 1),
            );
            assert!(
                b > 0.8,
                "{} at {rate} Hz: no periodic note body",
                note.pitch
            );
            let fraction = 0.5 * (a - c) / (a - 2.0 * b + c);
            let measured = rate as f64 / (peak as f64 + fraction);
            let cents = 1200.0 * (measured / expected).log2();
            maximum_cents = maximum_cents.max(cents.abs());
            assert!(
                cents.abs() < 3.0,
                "{} at {rate} Hz: {cents:.3} cents",
                note.pitch
            );
        }
        eprintln!("Chromatic phrase at {rate} Hz: maximum error {maximum_cents:.3} cents");
    }
}

#[test]
fn phrase_portamento_is_shared_across_adjacent_phonemes() {
    let notes = vec![
        UNote::new("ka", "C4", 0.0, 500.0),
        UNote::new("ki", "D4", 500.0, 500.0),
    ];
    let curve = TrackRenderer::phrase_pitch_notes(&notes);
    let at = |time| TrackRenderer::phrase_pitch_cents_at(&curve, time, 0.0);
    assert!((at(450.0) - 6000.0).abs() < 1e-6);
    assert!((at(460.0) - 6000.0).abs() < 1e-6);
    assert!((at(500.0) - 6100.0).abs() < 1e-6);
    assert!((at(540.0) - 6200.0).abs() < 1e-6);
}

#[test]
fn phrase_pitch_adds_vibrato_on_top_of_the_manual_pitchbend() {
    let mut note = UNote::new("a", "C4", 0.0, 500.0);
    note.pitch_bend.points = vec![
        crate::project::model::UPitchBendPoint {
            time_offset_ms: 0.0,
            pitch_offset_cents: 50.0,
            shape: "l".to_string(),
        },
        crate::project::model::UPitchBendPoint {
            time_offset_ms: 500.0,
            pitch_offset_cents: 50.0,
            shape: "l".to_string(),
        },
    ]
    .into();
    note.vibrato.length_pct = 50.0;
    note.vibrato.depth_cents = 20.0;
    note.vibrato.period_ms = 100.0;
    note.vibrato.fade_in_pct = 0.0;
    note.vibrato.fade_out_pct = 0.0;

    let curve = TrackRenderer::phrase_pitch_notes(&[note]);
    let combined = TrackRenderer::phrase_pitch_cents_at(&curve, 375.0, 0.0);

    assert!((combined - 6070.0).abs() < 1e-6);
}

#[test]
fn vc_transitions_render_smoothly_without_discontinuities_or_empty_holes() {
    let directory = tempfile::tempdir().unwrap();
    let sample_rate = 44_100;
    let source: Vec<f32> = (0..sample_rate)
        .map(|i| (i as f32 * std::f32::consts::TAU * 220.0 / sample_rate as f32).sin() * 0.25)
        .collect();
    for name in ["ka.wav", "at.wav", "ta.wav"] {
        TrackRenderer::save_wav_samples(directory.path().join(name), &source, sample_rate).unwrap();
    }
    std::fs::write(
        directory.path().join("oto.ini"),
        "ka.wav=ka,10,100,-500,10,0\nat.wav=a t,50,90,-140,70,35\nta.wav=ta,20,80,-600,70,35\n",
    )
    .unwrap();
    let voicebank = Voicebank::new(directory.path()).unwrap();
    // Manual mode: user places ka -> a t -> ta
    let notes = vec![
        UNote::new("ka", "C4", 0.0, 400.0),
        UNote::new("a t", "C4", 400.0, 80.0),
        UNote::new("ta", "D4", 480.0, 400.0),
    ];
    let audio = TrackRenderer::render_track_with_drivers(
        &notes,
        &voicebank,
        sample_rate,
        120.0,
        &NativeResamplerDriver,
        &NativeWavtoolDriver,
        None,
    );

    assert!(
        !audio.is_empty(),
        "Rendered track buffer should not be empty"
    );
    let max_amp = audio.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
    assert!(
        max_amp > 0.01,
        "Audio must not be silent, max_amp={max_amp}"
    );

    // Check transition interval around 380ms..500ms: no sudden discontinuity or harsh spike
    let start_sample = (380.0 * 44.1) as usize;
    let end_sample = (500.0 * 44.1) as usize;
    let max_jump = audio[start_sample..end_sample]
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(
        max_jump < 0.25,
        "Detected discontinuity in VC transition: jump was {max_jump}"
    );

    let boundary_rms: Vec<_> = [390.0, 430.0, 470.0]
        .into_iter()
        .map(|center_ms| {
            let center = (center_ms * 44.1) as usize;
            window_rms(&audio[center - 220..center + 220], 441, false)
        })
        .collect();
    let minimum = boundary_rms.iter().copied().fold(f32::INFINITY, f32::min);
    let maximum = boundary_rms.iter().copied().fold(0.0f32, f32::max);
    assert!(
        minimum > 0.005,
        "VC boundary energy collapsed: {boundary_rms:?}"
    );
    assert!(
        maximum / minimum < 8.0,
        "VC boundary energy changed abruptly: {boundary_rms:?}"
    );
}
