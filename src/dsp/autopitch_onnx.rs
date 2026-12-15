//! ONNX inference for both UtauV AutoPitch generations: temporal pitch curves
//! and the legacy per-note model with phoneme vocabulary sidecar.

use crate::project::model::{UNote, UPitchBendPoint};
use ort::{
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

const MAX_CACHED_SESSIONS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SessionCacheKey {
    canonical_path: PathBuf,
    file_len: u64,
    modified: Option<SystemTime>,
}

impl SessionCacheKey {
    fn from_path(model_path: &Path) -> Result<Self, String> {
        let metadata = std::fs::metadata(model_path).map_err(|e| {
            format!(
                "Modelo AutoPitch ONNX não encontrado em '{}': {e}. Verifique o caminho em Preferências > Motor / AutoPitch ou instale o pacote do modelo ONNX.",
                model_path.display()
            )
        })?;
        let canonical_path =
            std::fs::canonicalize(model_path).unwrap_or_else(|_| model_path.to_path_buf());
        Ok(Self {
            canonical_path,
            file_len: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }
}

struct SessionCache<V = Arc<Mutex<Session>>> {
    entries: Vec<(SessionCacheKey, V)>,
}

impl<V: Clone> SessionCache<V> {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn get(&mut self, key: &SessionCacheKey) -> Option<V> {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(pos);
        let value = entry.1.clone();
        self.entries.insert(0, entry);
        Some(value)
    }

    fn insert(&mut self, key: SessionCacheKey, value: V) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        }
        self.entries.insert(0, (key, value));
        while self.entries.len() > MAX_CACHED_SESSIONS {
            self.entries.pop();
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
    }
}

static SESSION_CACHE: LazyLock<Mutex<SessionCache>> =
    LazyLock::new(|| Mutex::new(SessionCache::new()));

pub fn clear_session_cache() {
    let mut cache = SESSION_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.clear();
}

fn get_or_load_session(model_path: &Path) -> Result<Arc<Mutex<Session>>, String> {
    let key = SessionCacheKey::from_path(model_path)?;
    {
        let mut cache = SESSION_CACHE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(session) = cache.get(&key) {
            return Ok(session);
        }
    }

    let session = Session::builder().map_err(|e| format!("Falha ao inicializar o ONNX Runtime ({e}). Verifique se a biblioteca dinâmica ONNX Runtime está disponível no sistema."))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| format!("Falha ao configurar otimização ONNX: {e}"))?
        .commit_from_file(model_path)
        .map_err(|e| format!("Não foi possível carregar o modelo ONNX '{}': {e}. Verifique se o arquivo não está corrompido e é compatível com ONNX Runtime.", model_path.display()))?;
    let session = Arc::new(Mutex::new(session));

    let mut cache = SESSION_CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    cache.insert(key, Arc::clone(&session));
    Ok(session)
}

pub fn diagnose_autopitch_assets(
    model_path: &Path,
    vocab_path: Option<&Path>,
) -> Result<(), String> {
    let metadata = std::fs::metadata(model_path).map_err(|e| {
        format!(
            "Modelo AutoPitch ONNX não encontrado em '{}': {e}. Verifique o caminho em Preferências > Motor / AutoPitch ou instale o pacote do modelo ONNX.",
            model_path.display()
        )
    })?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(format!(
            "O arquivo de modelo AutoPitch ONNX em '{}' está vazio ou inválido. Reinstale o modelo ONNX.",
            model_path.display()
        ));
    }
    if let Some(vpath) = vocab_path {
        let vmeta = std::fs::metadata(vpath).map_err(|e| {
            format!(
                "Vocabulário AutoPitch ('{}') não encontrado: {e}. Certifique-se de que phoneme_vocab.yaml acompanha o modelo legado.",
                vpath.display()
            )
        })?;
        if !vmeta.is_file() || vmeta.len() == 0 {
            return Err(format!(
                "O arquivo de vocabulário AutoPitch '{}' está vazio ou inválido.",
                vpath.display()
            ));
        }
    }
    Ok(())
}

pub fn apply(
    notes: &mut [UNote],
    selected: Option<&[usize]>,
    bpm: f64,
    model_path: &Path,
    vocab_path: Option<&Path>,
) -> Result<usize, String> {
    if notes.is_empty() {
        return Ok(0);
    }
    diagnose_autopitch_assets(model_path, vocab_path)?;
    let session_arc = get_or_load_session(model_path)?;
    let mut session = session_arc
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if session.inputs.iter().any(|input| input.name == "features") {
        return apply_temporal_model(notes, selected, bpm, model_path, &mut session);
    }
    let vocab = load_vocab(vocab_path.ok_or("O modelo legado precisa de phoneme_vocab.yaml.")?)?;
    let unk = *vocab
        .get("<UNK>")
        .ok_or("O vocabulário precisa conter o token <UNK>.")?;
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by(|&a, &b| notes[a].position_ms.total_cmp(&notes[b].position_ms));

    let mut features = vec![0.0f32; notes.len() * 7];
    let mut phonemes = vec![unk; notes.len()];
    let ticks_per_ms = bpm.max(1.0) * 480.0 / 60_000.0;
    for (seq_i, &idx) in order.iter().enumerate() {
        let note = &notes[idx];
        let base = seq_i * 7;
        features[base] = (note.duration_ms.max(0.0) * ticks_per_ms / 480.0) as f32;
        let lyric = note.phonetic_hint.as_deref().unwrap_or(&note.lyric).trim();
        phonemes[seq_i] = *vocab.get(lyric).unwrap_or(&unk);
        if seq_i > 0 {
            let prev = &notes[order[seq_i - 1]];
            features[base + 1] = (f32::from(note.midi_key()) - f32::from(prev.midi_key())) / 127.0;
            features[base + 3] = if note.position_ms > prev.position_ms + prev.duration_ms {
                1.0
            } else {
                0.0
            };
            features[base + 5] = 1.0;
        }
        if seq_i + 1 < order.len() {
            let next = &notes[order[seq_i + 1]];
            features[base + 2] = (f32::from(next.midi_key()) - f32::from(note.midi_key())) / 127.0;
            features[base + 6] = 1.0;
        }
    }

    let seq_len = notes.len();
    let f_tensor = Tensor::<f32>::from_array((vec![1, seq_len, 7], features))
        .map_err(|e| format!("Entrada note_features inválida: {e}"))?
        .into_dyn();
    let p_tensor = Tensor::<i64>::from_array((vec![1, seq_len], phonemes))
        .map_err(|e| format!("Entrada phoneme_indices inválida: {e}"))?
        .into_dyn();
    let output = session
        .run(vec![
            ("note_features", f_tensor),
            ("phoneme_indices", p_tensor),
        ])
        .map_err(|e| format!("Inferência AutoPitch falhou: {e}"))?;
    let result = output
        .get("pitch_params")
        .ok_or("O modelo ONNX não retornou a saída pitch_params.")?;
    let (shape, params) = result
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("Saída pitch_params inválida: {e}"))?;
    if shape.len() != 3
        || shape[0] != 1
        || shape[1] != seq_len as i64
        || !matches!(shape[2], 15 | 21)
    {
        return Err(format!("Formato de saída AutoPitch incompatível: {shape:?}; esperado [1, {seq_len}, 15] ou [1, {seq_len}, 21]."));
    }
    let points_per_note = shape[2] as usize / 3;
    let selected_set: Option<std::collections::HashSet<usize>> =
        selected.map(|s| s.iter().copied().collect());
    let mut changed = 0;
    for (seq_i, &idx) in order.iter().enumerate() {
        if selected_set.as_ref().is_some_and(|set| !set.contains(&idx)) {
            continue;
        }
        let duration = notes[idx].duration_ms.max(1.0);
        let start = seq_i * points_per_note * 3;
        let mut points = Vec::new();
        let mut last_x_ms = 0.0f64;
        for point_i in 0..points_per_note {
            let offset = start + point_i * 3;
            let x = params[offset] as f64;
            let y = params[offset + 1] as f64;
            let shape_value = params[offset + 2] as f64;
            if x.abs() < 1e-5 && y.abs() < 1e-5 && shape_value.abs() < 1e-5 {
                continue;
            }
            let x_ms = x * duration;
            let shape_idx = (shape_value * 5.0).round().clamp(0.0, 5.0) as usize;
            let shape = ["io", "i", "o", "l", "io", "io"][shape_idx];
            points.push(UPitchBendPoint {
                time_offset_ms: x_ms.clamp(-duration, duration * 2.0),
                pitch_offset_cents: (y * 100.0).clamp(-1200.0, 1200.0),
                shape: shape.into(),
            });
            last_x_ms = x_ms;
        }
        if !points.is_empty() {
            points.push(UPitchBendPoint {
                time_offset_ms: (last_x_ms + duration * 0.15).clamp(-duration, duration * 2.0),
                pitch_offset_cents: 0.0,
                shape: "io".into(),
            });
            points.sort_by(|a, b| a.time_offset_ms.total_cmp(&b.time_offset_ms));
            notes[idx].pitch_bend.points = points.into();
            notes[idx].pitch_bend.snap_first = true;
            changed += 1;
        }
    }
    Ok(changed)
}

fn apply_temporal_model(
    notes: &mut [UNote],
    selected: Option<&[usize]>,
    bpm: f64,
    model_path: &Path,
    session: &mut Session,
) -> Result<usize, String> {
    let config_path = model_path.with_file_name("autopitch.onnx.config.json");
    let config: serde_json::Value = std::fs::read_to_string(&config_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let data = &config["data"];
    let infer = &config["infer"];
    let dt = data["dt"].as_i64().unwrap_or(5).max(1) as i32;
    let channels = config["model"]["in_channels"]
        .as_u64()
        .unwrap_or(10)
        .clamp(2, 32) as usize;
    let pitch_center = data["pitch_center"].as_f64().unwrap_or(60.0) as f32;
    let pitch_scale = data["pitch_scale"].as_f64().unwrap_or(24.0) as f32;
    let interval_clip = data["interval_clip"].as_i64().unwrap_or(24) as i32;
    let interval_scale = data["interval_scale"].as_f64().unwrap_or(24.0) as f32;
    let note_len_norm = data["note_len_norm"].as_f64().unwrap_or(480.0) as f32;
    let note_len_clip = data["note_len_clip"].as_f64().unwrap_or(4.0) as f32;
    let note_len_scale = data["note_len_scale"].as_f64().unwrap_or(4.0) as f32;
    let pad = infer["pad_ticks"].as_i64().unwrap_or(2).max(0) as i32;
    let chunk_size = infer["chunk_size"].as_i64().unwrap_or(2048).clamp(64, 8192) as usize;
    let overlap = infer["chunk_overlap"].as_i64().unwrap_or(128).max(0) as usize;
    let smooth_window = infer["smooth_window"].as_i64().unwrap_or(9).max(1) as usize;
    let pitd_clamp = data["pitd_clamp"].as_f64().unwrap_or(1200.0) as f32;
    let output_clamp = infer["clamp_output"].as_f64().unwrap_or(1200.0) as f32;
    let tail_ticks = data["post_note_tail_ticks"].as_i64().unwrap_or(90).max(0) as i32;
    let tail_max_gap = data["post_note_tail_max_gap_ticks"]
        .as_i64()
        .unwrap_or(160)
        .max(0) as i32;
    let ticks_per_ms = bpm.max(1.0) * 480.0 / 60_000.0;
    let mut order: Vec<usize> = (0..notes.len()).collect();
    order.sort_by(|&a, &b| notes[a].position_ms.total_cmp(&notes[b].position_ms));
    let positions: Vec<i32> = order
        .iter()
        .map(|&i| (notes[i].position_ms * ticks_per_ms).round() as i32)
        .collect();
    let durations: Vec<i32> = order
        .iter()
        .map(|&i| (notes[i].duration_ms * ticks_per_ms).round().max(1.0) as i32)
        .collect();
    let grid_start = ((positions.iter().copied().min().unwrap_or(0) - pad).max(0) / dt) * dt;
    let grid_end_raw = positions
        .iter()
        .zip(&durations)
        .map(|(p, d)| p + d)
        .max()
        .unwrap_or(grid_start)
        + pad;
    let grid_end = ((grid_end_raw + dt - 1) / dt) * dt;
    let t_len = ((grid_end - grid_start) / dt).max(1) as usize;
    let mut features = vec![0.0f32; channels * t_len];
    let mut mask = vec![false; t_len];
    let has_classes = session.inputs.iter().any(|i| i.name == "phoneme_class_ids");
    let has_lyrics = session.inputs.iter().any(|i| i.name == "lyric_ids");
    let mut lyric_ids = vec![9i64; t_len];
    for t in 0..t_len {
        if channels > 1 {
            features[t_len + t] = 1.0;
        }
    }
    for seq in 0..order.len() {
        let note = &notes[order[seq]];
        let pos = positions[seq];
        let dur = durations[seq];
        let end = pos + dur;
        let start_idx = ((pos - grid_start + dt - 1) / dt).clamp(0, t_len as i32) as usize;
        let end_idx = ((end - grid_start + dt - 1) / dt).clamp(0, t_len as i32) as usize;
        if end_idx <= start_idx {
            continue;
        }
        let prev = seq.checked_sub(1);
        let next = (seq + 1 < order.len()).then_some(seq + 1);
        let pitch = f32::from(note.midi_key());
        let prev_interval = prev
            .map(|i| {
                (pitch as i32 - i32::from(notes[order[i]].midi_key()))
                    .clamp(-interval_clip, interval_clip)
            })
            .unwrap_or(0);
        let next_interval = next
            .map(|i| {
                (i32::from(notes[order[i]].midi_key()) - pitch as i32)
                    .clamp(-interval_clip, interval_clip)
            })
            .unwrap_or(0);
        let legato_prev = prev.is_some_and(|i| positions[i] + durations[i] == pos) as u8 as f32;
        let legato_next = next.is_some_and(|i| end == positions[i]) as u8 as f32;
        let base_pitch = (pitch - pitch_center) / pitch_scale.max(1.0);
        let note_len = ((dur as f32 / note_len_norm.max(1.0)).clamp(0.0, note_len_clip))
            / note_len_scale.max(1.0);
        let cls = classify(&note.lyric);
        for t in start_idx..end_idx {
            let tick = grid_start + t as i32 * dt;
            mask[t] = true;
            features[t] = base_pitch;
            if channels > 2 && tick == ((pos + dt - 1) / dt) * dt {
                features[2 * t_len + t] = 1.0;
            }
            if channels > 3 && t == end_idx - 1 {
                features[3 * t_len + t] = 1.0;
            }
            if channels > 4 {
                features[4 * t_len + t] = ((tick - pos) as f32 / dur as f32).clamp(0.0, 1.0);
            }
            if channels > 5 {
                features[5 * t_len + t] = note_len;
            }
            if channels > 6 {
                features[6 * t_len + t] = prev_interval as f32 / interval_scale.max(1.0);
            }
            if channels > 7 {
                features[7 * t_len + t] = next_interval as f32 / interval_scale.max(1.0);
            }
            if channels > 8 {
                features[8 * t_len + t] = legato_prev;
            }
            if channels > 9 {
                features[9 * t_len + t] = legato_next;
            }
            if channels > 1 {
                features[t_len + t] = 0.0;
            }
            lyric_ids[t] = cls;
        }
        let gap = next
            .map(|i| (positions[i] - end).max(0))
            .unwrap_or(tail_ticks);
        let tail_len = tail_ticks.min(tail_max_gap).min(gap);
        if tail_len > 0 {
            let tail_end =
                (((end + tail_len - grid_start + dt - 1) / dt).clamp(0, t_len as i32)) as usize;
            for t in end_idx..tail_end {
                let tick = grid_start + t as i32 * dt;
                mask[t] = true;
                features[t] = base_pitch;
                if channels > 4 {
                    features[4 * t_len + t] =
                        1.0 + ((tick - end) as f32 / tail_len as f32).clamp(0.0, 1.0);
                }
                if channels > 5 {
                    features[5 * t_len + t] = note_len;
                }
                if channels > 6 {
                    features[6 * t_len + t] = prev_interval as f32 / interval_scale.max(1.0);
                }
                if channels > 7 {
                    features[7 * t_len + t] = next_interval as f32 / interval_scale.max(1.0);
                }
                if channels > 8 {
                    features[8 * t_len + t] = legato_prev;
                }
                if channels > 9 {
                    features[9 * t_len + t] = legato_next;
                }
                if channels > 1 {
                    features[t_len + t] = 0.0;
                }
                lyric_ids[t] = cls;
            }
        }
    }
    let mut predicted = vec![0.0f32; t_len];
    let mut weights = vec![0.0f32; t_len];
    let step = chunk_size.saturating_sub(overlap).max(1);
    let inputs: Vec<String> = session.inputs.iter().map(|i| i.name.clone()).collect();
    for chunk_start in (0..t_len).step_by(step) {
        let win = (t_len - chunk_start).min(chunk_size);
        let model_len = chunk_size.max(win);
        let mut chunk = vec![0.0f32; channels * model_len];
        for c in 0..channels {
            chunk[c * model_len..c * model_len + win]
                .copy_from_slice(&features[c * t_len + chunk_start..c * t_len + chunk_start + win]);
        }
        if channels > 1 {
            for t in win..model_len {
                chunk[model_len + t] = 1.0;
            }
        }
        let note_idx = if inputs.iter().any(|n| n == "note_idx") {
            let mut ids = vec![-1i64; model_len];
            let mut current = -1i64;
            let mut was_voiced = false;
            for t in 0..win {
                let voiced = chunk[model_len + t] < 0.5;
                let onset = channels > 2 && chunk[2 * model_len + t] > 0.5;
                if voiced && (onset || !was_voiced) {
                    current += 1;
                }
                ids[t] = if voiced { current.max(0) } else { -1 };
                was_voiced = voiced;
            }
            Some(ids)
        } else {
            None
        };
        let mut named = vec![(
            "features",
            Tensor::<f32>::from_array((vec![1, channels, model_len], chunk))
                .map_err(|e| e.to_string())?
                .into_dyn(),
        )];
        if has_classes || has_lyrics {
            let mut ids = vec![9i64; model_len];
            ids[..win].copy_from_slice(&lyric_ids[chunk_start..chunk_start + win]);
            let name = if has_classes {
                "phoneme_class_ids"
            } else {
                "lyric_ids"
            };
            named.push((
                name,
                Tensor::<i64>::from_array((vec![1, model_len], ids))
                    .map_err(|e| e.to_string())?
                    .into_dyn(),
            ));
        }
        if let Some(ids) = note_idx {
            named.push((
                "note_idx",
                Tensor::<i64>::from_array((vec![1, model_len], ids))
                    .map_err(|e| e.to_string())?
                    .into_dyn(),
            ));
        }
        let output = session
            .run(named)
            .map_err(|e| format!("Inferência AutoPitch curve falhou: {e}"))?;
        let tensor = output
            .get("pitd_base_residual")
            .ok_or("Saída pitd_base_residual ausente no modelo.")?;
        let (dims, values) = tensor
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        if values.len() < 2 * model_len {
            return Err(format!("Saída AutoPitch temporal inesperada: {dims:?}"));
        }
        for t in 0..win {
            predicted[chunk_start + t] += values[t];
            weights[chunk_start + t] += 1.0;
        }
    }
    for t in 0..t_len {
        predicted[t] = (predicted[t] / weights[t].max(1.0)).clamp(-1.0, 1.0) * pitd_clamp;
    }
    if smooth_window > 1 {
        let raw = predicted.clone();
        let radius = smooth_window / 2;
        for t in 0..t_len {
            let a = t.saturating_sub(radius);
            let b = (t + radius + 1).min(t_len);
            let sum: f32 = raw[a..b].iter().sum();
            predicted[t] = sum / (b - a).max(1) as f32;
        }
    }
    let mut changed = 0;
    for (seq, &idx) in order.iter().enumerate() {
        if selected.is_some_and(|s| !s.contains(&idx)) {
            continue;
        }
        let start_tick = positions[seq];
        let end_tick = start_tick + durations[seq];
        let mut points = Vec::new();
        for t in 0..t_len {
            let tick = grid_start + t as i32 * dt;
            if tick < start_tick || tick > end_tick || !mask[t] {
                continue;
            }
            let time_ms = (tick - start_tick) as f64 / ticks_per_ms;
            let cents = predicted[t].clamp(-output_clamp, output_clamp) as f64;
            if !cents.is_finite() {
                continue;
            }
            points.push(UPitchBendPoint {
                time_offset_ms: time_ms,
                pitch_offset_cents: cents,
                shape: "s".into(),
            });
        }
        if points.len() >= 2 {
            notes[idx].pitch_bend.points = points.into();
            notes[idx].pitch_bend.snap_first = false;
            changed += 1;
        }
    }
    Ok(changed)
}

fn classify(lyric: &str) -> i64 {
    let token = lyric.trim().to_lowercase();
    if token.is_empty() || ["r", "rest", "息", "吸", "pau", "sil"].contains(&token.as_str()) {
        return 9;
    }
    if [
        "あ", "い", "う", "え", "お", "a", "i", "u", "e", "o", "aa", "ae", "ah", "ao", "aw", "eh",
        "er", "ih", "iy", "ow", "oy", "uh", "uw",
    ]
    .contains(&token.as_str())
    {
        return 0;
    }
    if token.starts_with('ん') || token.starts_with('n') || token.starts_with('m') {
        return 1;
    }
    if token.starts_with('ら')
        || token.starts_with('り')
        || token.starts_with('る')
        || token.starts_with('れ')
        || token.starts_with('ろ')
        || token.starts_with('l')
        || token.starts_with('r')
    {
        return 2;
    }
    if ["s", "sh", "しゃ", "し", "す", "せ", "そ", "z", "じ", "ず"]
        .iter()
        .any(|p| token.starts_with(p))
    {
        return 3;
    }
    if ["ts", "ch", "ち", "つ", "っ"]
        .iter()
        .any(|p| token.starts_with(p))
    {
        return 6;
    }
    if [
        "k", "t", "p", "b", "d", "g", "か", "き", "く", "け", "こ", "た", "て", "と",
    ]
    .iter()
    .any(|p| token.starts_with(p))
    {
        return 4;
    }
    if token.starts_with('h')
        || token.starts_with('f')
        || token.starts_with('は')
        || token.starts_with('ふ')
    {
        return 5;
    }
    if token.starts_with('y')
        || token.starts_with('w')
        || token.starts_with('や')
        || token.starts_with('ゆ')
        || token.starts_with('よ')
    {
        return 7;
    }
    10
}

fn load_vocab(path: &Path) -> Result<HashMap<String, i64>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Não foi possível ler {}: {e}", path.display()))?;
    let root: yaml_serde::Value =
        yaml_serde::from_str(&text).map_err(|e| format!("Vocabulário YAML inválido: {e}"))?;
    let mapping = root
        .get("phoneme_to_idx")
        .and_then(yaml_serde::Value::as_mapping)
        .ok_or("O vocabulário precisa ter um mapa phoneme_to_idx.")?;
    let mut vocab = HashMap::new();
    for (key, value) in mapping {
        let Some(key) = key.as_str() else { continue };
        if let Some(id) = value.as_i64() {
            vocab.insert(key.to_string(), id);
        } else if let Some(id) = value.as_str().and_then(|s| s.parse().ok()) {
            vocab.insert(key.to_string(), id);
        }
    }
    Ok(vocab)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnose_autopitch_assets_reports_missing_and_empty_files() {
        let missing = Path::new("/tmp/kamafeu_nonexistent_autopitch_model_12345.onnx");
        let err = diagnose_autopitch_assets(missing, None).unwrap_err();
        assert!(err.contains("não encontrado"));
        assert!(err.contains("Preferências"));

        let temp_dir = tempfile::tempdir().unwrap();
        let empty_model = temp_dir.path().join("empty.onnx");
        std::fs::write(&empty_model, b"").unwrap();
        let err_empty = diagnose_autopitch_assets(&empty_model, None).unwrap_err();
        assert!(err_empty.contains("vazio ou inválido"));

        let valid_dummy = temp_dir.path().join("dummy.onnx");
        std::fs::write(&valid_dummy, b"onnx-placeholder").unwrap();
        let missing_vocab = temp_dir.path().join("missing_vocab.yaml");
        let err_vocab = diagnose_autopitch_assets(&valid_dummy, Some(&missing_vocab)).unwrap_err();
        assert!(err_vocab.contains("phoneme_vocab.yaml"));
    }

    #[test]
    fn session_cache_key_normalizes_path_and_invalidates_on_file_change() {
        let temp_dir = tempfile::tempdir().unwrap();
        let model = temp_dir.path().join("autopitch.onnx");
        std::fs::write(&model, b"model-v1").unwrap();

        let key1 = SessionCacheKey::from_path(&model).unwrap();
        let alias_path = temp_dir.path().join(".").join("autopitch.onnx");
        let key2 = SessionCacheKey::from_path(&alias_path).unwrap();
        assert_eq!(key1, key2);

        std::fs::write(&model, b"model-v2-longer-payload").unwrap();
        let key3 = SessionCacheKey::from_path(&model).unwrap();
        assert_ne!(key1, key3);
    }

    #[test]
    fn session_cache_evicts_least_recently_used_and_clears() {
        let make_key = |idx: u64| SessionCacheKey {
            canonical_path: PathBuf::from(format!("/tmp/model-{idx}.onnx")),
            file_len: 100 + idx,
            modified: None,
        };
        let mut cache: SessionCache<u32> = SessionCache::new();
        for idx in 0..MAX_CACHED_SESSIONS as u64 {
            cache.insert(make_key(idx), idx as u32);
        }
        // Promote key 0 to MRU; key 1 is now the LRU entry.
        assert_eq!(cache.get(&make_key(0)), Some(0));

        // Inserting one more entry must evict key 1, while keeping key 0.
        cache.insert(make_key(99), 99);
        assert_eq!(cache.get(&make_key(1)), None);
        assert_eq!(cache.get(&make_key(0)), Some(0));
        assert_eq!(cache.get(&make_key(99)), Some(99));

        cache.clear();
        assert_eq!(cache.get(&make_key(0)), None);
        assert_eq!(cache.get(&make_key(99)), None);
    }
}
