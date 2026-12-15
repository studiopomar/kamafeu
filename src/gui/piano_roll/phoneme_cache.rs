use super::*;

pub(super) fn draw(
    notes: &[UNote],
    state: &mut PianoRollState,
    voicebank: Option<&Voicebank>,
    phonemizer_mode: crate::phonemizer::PhonemizerMode,
    diffsinger: Option<(
        &crate::voicebank::diffsinger::DiffSingerBank,
        &str,
        crate::voicebank::diffsinger::DiffSingerPhonemizer,
        &str,
    )>,
) {
    // Consonant timing drags only adjust the selected note's boundary. Its
    // handle geometry reads the live note value directly, so rebuilding the
    // phonemizer cache here would redo the whole phrase on every pointer frame.
    // The drag handlers invalidate this cache when the gesture ends.
    let dragging_consonant_timing = state.dragging_note_consonant.is_some()
        || state
            .dragging_phoneme_handle
            .is_some_and(|(_, kind, _, _)| kind == 2);
    if dragging_consonant_timing {
        return;
    }

    {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        if let Some((bank, language, phonemizer, speaker)) = diffsinger {
            bank.root.hash(&mut hasher);
            language.hash(&mut hasher);
            phonemizer.hash(&mut hasher);
            speaker.hash(&mut hasher);
        }
        if let Some(vb) = voicebank {
            vb.name.hash(&mut hasher);
            vb.prefix_map.selected_color().hash(&mut hasher);
        }
        phonemizer_mode.hash(&mut hasher);
        let context_hash = hasher.finish();
        // Camera movement and menu interaction do not change synthesis data.
        // Comparing the retained notes avoids JSON allocation/serialization on
        // every repaint while still detecting every field, including overrides.
        if state.phoneme_cache_hash != 0
            && state.phoneme_cache_context_hash == context_hash
            && state.phoneme_cache_notes == notes
        {
            return;
        }
        notes.len().hash(&mut hasher);
        for note in notes {
            serde_json::to_vec(note)
                .unwrap_or_else(|_| format!("{note:?}").into_bytes())
                .hash(&mut hasher);
        }
        let new_hash = hasher.finish();
        state.phoneme_cache_context_hash = context_hash;
        notes.clone_into(&mut state.phoneme_cache_notes);
        if new_hash != state.phoneme_cache_hash {
            state.phoneme_cache_hash = new_hash;
            state.phoneme_cache = vec![String::new(); notes.len()];
            state.note_phonemes_cache = vec![Vec::new(); notes.len()];
            state.oto_consonant_cache = vec![0.0; notes.len()];
            state.oto_preutter_cache = vec![0.0; notes.len()];
            state.oto_overlap_cache = vec![0.0; notes.len()];
            #[cfg(not(target_arch = "wasm32"))]
            if let Some((bank, language, phonemizer, speaker)) = diffsinger {
                for (note_index, note) in notes.iter().enumerate() {
                    match crate::voicebank::diffsinger_render::phone_sequence(
                        bank, note, language, phonemizer,
                    ) {
                        Ok(phones) => {
                            let frame_ms = bank.hop_size as f64 * 1000.0 / bank.sample_rate as f64;
                            let timing =
                                crate::voicebank::diffsinger_render::phoneme_durations_with_offsets(
                                    bank,
                                    note,
                                    &phones,
                                    frame_ms,
                                    language,
                                    speaker,
                                    crate::voicebank::diffsinger::ExecutionProvider::Cpu,
                                );
                            let Ok((durations, onset)) = timing else {
                                if let Some(text) = state.phoneme_cache.get_mut(note_index) {
                                    *text = format!("⚠ {}", timing.unwrap_err());
                                }
                                continue;
                            };
                            let mut position = onset;
                            for (phone, duration) in phones.into_iter().zip(durations) {
                                if let Some(text) = state.phoneme_cache.get_mut(note_index) {
                                    if !text.is_empty() {
                                        text.push_str(" [");
                                        text.push_str(&phone);
                                        text.push(']');
                                    } else {
                                        *text = phone.clone();
                                    }
                                }
                                if let Some(entries) = state.note_phonemes_cache.get_mut(note_index)
                                {
                                    entries.push(CachedPhoneme {
                                        alias: phone,
                                        relative_position_ms: position,
                                        duration_ms: duration,
                                        ..CachedPhoneme::default()
                                    });
                                }
                                position += duration;
                            }
                        }
                        Err(error) => {
                            if let Some(text) = state.phoneme_cache.get_mut(note_index) {
                                *text = format!("⚠ {error}");
                            }
                        }
                    }
                }
            } else if let Some(vb) = voicebank {
                let phones = crate::phonemizer::JapanesePhonemizer::apply_phonemizer(
                    notes,
                    vb,
                    phonemizer_mode,
                );
                let timing_inputs = crate::renderer::timing::plan_inputs(&phones, vb, 0.0);
                let timings = crate::renderer::timing::resolve_phoneme_timings(&timing_inputs);
                let envelopes =
                    crate::renderer::timing::resolve_openutau_envelopes(&phones, &timings);
                for ((p, timing), envelope) in phones.into_iter().zip(timings).zip(envelopes) {
                    if p.note_index < state.phoneme_cache.len() {
                        let is_first_phone = state.note_phonemes_cache[p.note_index].is_empty();
                        if is_first_phone {
                            if let Some(entry) = vb.find_entry(&p.lyric, &p.pitch) {
                                state.oto_consonant_cache[p.note_index] = entry.consonant.max(0.0);
                                state.oto_preutter_cache[p.note_index] =
                                    entry.preutterance.max(0.0);
                                state.oto_overlap_cache[p.note_index] = entry.overlap;
                            }
                        }
                        if state.phoneme_cache[p.note_index].is_empty() {
                            state.phoneme_cache[p.note_index] = p.lyric.clone();
                        } else {
                            state.phoneme_cache[p.note_index] =
                                format!("{} [{}]", state.phoneme_cache[p.note_index], p.lyric);
                        }
                        let note_pos = notes[p.note_index].position_ms;
                        let rel_pos = p.position_ms - note_pos;
                        let phone_index = state.note_phonemes_cache[p.note_index].len();
                        let has_dynamics_override = notes[p.note_index]
                            .phoneme_overrides
                            .iter()
                            .any(|item| item.index == phone_index && item.dynamics.is_some());
                        state.note_phonemes_cache[p.note_index].push(CachedPhoneme {
                            alias: p.lyric,
                            relative_position_ms: rel_pos,
                            duration_ms: p.duration_ms,
                            expressions: p.expressions.clone(),
                            flags: p.flags.clone(),
                            envelope: p.envelope.clone(),
                            vibrato: p.vibrato.clone(),
                            has_dynamics_override,
                            preutter_ms: timing.preutter_ms,
                            overlap_ms: timing.overlap_ms,
                            tail_intrude_ms: timing.tail_intrude_ms,
                            tail_overlap_ms: timing.tail_overlap_ms,
                            envelope_points: envelope.points,
                            auto_preutter_ms: envelope.auto_preutter_ms,
                            auto_overlap_ms: envelope.auto_overlap_ms,
                            consonant_velocity: envelope.velocity,
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_notes_reuse_cache_and_edits_or_invalidation_refresh_it() {
        let mut state = PianoRollState::default();
        let mut notes = vec![UNote::new("ka", "C4", 0.0, 500.0)];
        let refresh = |notes: &[UNote], state: &mut PianoRollState| {
            draw(
                notes,
                state,
                None,
                crate::phonemizer::PhonemizerMode::None,
                None,
            );
        };
        refresh(&notes, &mut state);
        let original_hash = state.phoneme_cache_hash;
        assert_ne!(original_hash, 0);
        assert_eq!(state.phoneme_cache_notes, notes);
        state.phoneme_cache[0] = "retained".to_owned();
        state.horizontal_scroll_offset = 1_000.0;
        state.vertical_scroll_offset = 300.0;
        refresh(&notes, &mut state);
        assert_eq!(state.phoneme_cache[0], "retained");
        assert_eq!(state.phoneme_cache_hash, original_hash);

        notes[0].expressions.consonant_timing_offset_ms = 25.0;
        refresh(&notes, &mut state);
        assert_ne!(state.phoneme_cache_hash, original_hash);
        assert_eq!(state.phoneme_cache_notes, notes);
        state.phoneme_cache[0] = "stale".to_owned();
        state.phoneme_cache_hash = 0;
        refresh(&notes, &mut state);
        assert_ne!(state.phoneme_cache[0], "stale");
    }

    #[test]
    fn consonant_timing_drags_defer_phoneme_cache_refresh() {
        for (note_drag, ruler_drag) in [(true, false), (false, true)] {
            let mut state = PianoRollState::default();
            state.phoneme_cache_hash = 123;
            state.dragging_note_consonant = note_drag.then_some((0, 10.0, 0.0, true));
            state.dragging_phoneme_handle = ruler_drag.then_some((0, 2, 10.0, 0.0));

            draw(
                &[],
                &mut state,
                None,
                crate::phonemizer::PhonemizerMode::None,
                None,
            );

            assert_eq!(state.phoneme_cache_hash, 123);
        }
    }
}
