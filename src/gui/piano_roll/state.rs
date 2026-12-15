use crate::gui::types::{AutoScrollMode, EditTool, GridSnapOption, PitchSubTool};
use crate::project::model::{UNote, UPitchBendPoint};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PitchVibratoGesture {
    pub note_index: usize,
    pub start_time_ms: f64,
    pub current_time_ms: f64,
    pub start_pitch_midi: f64,
    pub current_pitch_midi: f64,
}

impl PitchVibratoGesture {
    pub fn values(self, note_duration_ms: f64) -> Option<(f64, f64)> {
        if !note_duration_ms.is_finite() || note_duration_ms <= 0.0 {
            return None;
        }
        let length_pct = ((self.current_time_ms - self.start_time_ms).abs() / note_duration_ms
            * 100.0)
            .clamp(0.0, 100.0);
        let depth_cents =
            ((self.current_pitch_midi - self.start_pitch_midi).abs() * 100.0).clamp(0.0, 200.0);
        Some((length_pct, depth_cents))
    }
}

pub fn apply_pitch_vibrato_gesture(note: &mut UNote, gesture: PitchVibratoGesture) -> bool {
    let Some((length_pct, depth_cents)) = gesture.values(note.duration_ms) else {
        return false;
    };
    if length_pct < 0.5 {
        return false;
    }
    let changed = (note.vibrato.length_pct - length_pct).abs() > f64::EPSILON
        || (note.vibrato.depth_cents - depth_cents).abs() > f64::EPSILON;
    if changed {
        note.vibrato.length_pct = length_pct;
        note.vibrato.depth_cents = depth_cents;
    }
    changed
}
use eframe::egui::{Pos2, Rect};
use std::collections::HashSet;
use std::sync::{OnceLock, RwLock};

pub const PHONEME_SEPARATORS: [char; 5] = ['.', ',', ';', '|', '/'];

#[derive(Debug, Clone, Copy, Default)]
pub struct ArrangementMeterState {
    pub level: f32,
    pub peak: f32,
}

/// Render-time `oto.ini` geometry cached for one phoneme in the ruler.  A note can
/// expand into several aliases, so a note-level `oto.ini` cache is not enough to
/// show (or edit around) its real crossfades.
#[derive(Debug, Clone, Default)]
pub struct CachedPhoneme {
    pub alias: String,
    pub relative_position_ms: f64,
    pub duration_ms: f64,
    /// Expressions after phonemizer inheritance and indexed overrides.
    pub expressions: crate::project::model::UExpressions,
    /// Flags resolved for this phone, including per-phone flag overrides.
    pub flags: String,
    /// Per-phone envelope and vibrato after indexed overrides.
    pub envelope: crate::dsp::envelope::UtauEnvelope,
    pub vibrato: crate::dsp::pitch::VibratoParam,
    pub has_dynamics_override: bool,
    pub preutter_ms: f64,
    pub overlap_ms: f64,
    pub tail_intrude_ms: f64,
    pub tail_overlap_ms: f64,
    /// Five points resolved from the same OpenUtau timing calculation used by
    /// the renderer. X is relative to `relative_position_ms`, Y is gain.
    pub envelope_points: [(f64, f64); 5],
    pub auto_preutter_ms: f64,
    pub auto_overlap_ms: f64,
    pub consonant_velocity: f64,
}

pub fn active_phoneme_query(lyric: &str) -> &str {
    lyric
        .rsplit_once(PHONEME_SEPARATORS)
        .map_or(lyric, |(_, active)| active)
        .trim()
}

pub fn replace_active_phoneme(lyric: &str, alias: &str) -> String {
    let Some((separator_index, separator)) = lyric
        .char_indices()
        .rev()
        .find(|(_, character)| PHONEME_SEPARATORS.contains(character))
    else {
        return alias.to_string();
    };

    let active_start = separator_index + separator.len_utf8();
    let active = &lyric[active_start..];
    let whitespace_bytes = active.len() - active.trim_start().len();
    format!(
        "{}{}{}",
        &lyric[..active_start],
        &active[..whitespace_bytes],
        alias
    )
}

fn waveform_bucket_index(time_ms: f64) -> i64 {
    let bucket_ms = f64::from(waveform_cache_resolution());
    (time_ms / bucket_ms).floor() as i64
}

/// Maps an absolute project time to a screen coordinate.  All horizontally
/// scrolling piano-roll layers use this same affine transform so waveform,
/// grid, notes and playhead cannot accumulate different origins.
pub(crate) fn timeline_time_to_screen_x(
    content_left: f32,
    time_ms: f64,
    px_per_ms: f32,
    scroll_offset: f32,
) -> f32 {
    content_left + (time_ms * px_per_ms as f64) as f32 - scroll_offset
}

/// Returns the absolute timeline interval covered by a screen rectangle.
/// Keeping this conversion beside the shared affine transform prevents a
/// footer layer from sampling waveform data outside its actual viewport.
pub(crate) fn timeline_visible_time_range(
    viewport: Rect,
    content_left: f32,
    px_per_ms: f32,
    scroll_offset: f32,
) -> Option<(f64, f64)> {
    if !viewport.is_positive() || px_per_ms <= 0.0 {
        return None;
    }

    let origin_x = timeline_time_to_screen_x(content_left, 0.0, px_per_ms, scroll_offset);
    let start_ms = ((viewport.min.x - origin_x) / px_per_ms) as f64;
    let end_ms = ((viewport.max.x - origin_x) / px_per_ms) as f64;
    Some((start_ms, end_ms))
}

/// Returns the absolute screen-space edge where time zero starts for every
/// fixed piano-roll lane. Bottom panels must use the ruler's origin instead of
/// their own allocated rectangle because egui layouts may insert item spacing
/// between their gutter and canvas.
pub(crate) fn timeline_content_left(ruler_left: f32, keyboard_width: f32) -> f32 {
    ruler_left + keyboard_width
}

fn waveform_bucket_time(bucket: i64) -> f32 {
    (bucket as f64 * f64::from(waveform_cache_resolution())) as f32
}

/// Builds peaks on the global timeline.  The start of a progressive chunk is
/// only an offset into that timeline; it is never the origin of a new mip
/// grid.  This is also used by complete previews so both paths have identical
/// bucket boundaries.
fn waveform_buckets(
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
    start_offset_ms: f64,
) -> Vec<(f32, f32, f32)> {
    if samples.is_empty() || sample_rate == 0 || channels == 0 || !start_offset_ms.is_finite() {
        return Vec::new();
    }

    let ch = usize::from(channels);
    let total_frames = samples.len() / ch;
    if total_frames == 0 {
        return Vec::new();
    }

    let ms_per_frame = 1000.0 / sample_rate as f64;
    let mut buckets = std::collections::BTreeMap::<i64, (f32, f32)>::new();
    for (frame_index, frame) in samples.chunks(ch).take(total_frames).enumerate() {
        let time_ms = start_offset_ms + frame_index as f64 * ms_per_frame;
        let bucket = waveform_bucket_index(time_ms);
        for &sample in frame {
            if !sample.is_finite() {
                continue;
            }
            let entry = buckets.entry(bucket).or_insert((sample, sample));
            entry.0 = entry.0.min(sample);
            entry.1 = entry.1.max(sample);
        }
    }

    buckets
        .into_iter()
        .map(|(bucket, (min, max))| (waveform_bucket_time(bucket), min, max))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum MusicalScale {
    #[default]
    Chromatic,
    Major,
    NaturalMinor,
    HarmonicMinor,
    MelodicMinor,
    PentatonicMajor,
    PentatonicMinor,
    Blues,
    Dorian,
    Mixolydian,
}

impl MusicalScale {
    pub const ALL: [MusicalScale; 10] = [
        MusicalScale::Chromatic,
        MusicalScale::Major,
        MusicalScale::NaturalMinor,
        MusicalScale::HarmonicMinor,
        MusicalScale::MelodicMinor,
        MusicalScale::PentatonicMajor,
        MusicalScale::PentatonicMinor,
        MusicalScale::Blues,
        MusicalScale::Dorian,
        MusicalScale::Mixolydian,
    ];

    pub fn display_name(&self) -> &'static str {
        match self {
            MusicalScale::Chromatic => "Cromática (Livre)",
            MusicalScale::Major => "Maior (Jônio)",
            MusicalScale::NaturalMinor => "Menor Natural (Eólio)",
            MusicalScale::HarmonicMinor => "Menor Harmônica",
            MusicalScale::MelodicMinor => "Menor Melódica",
            MusicalScale::PentatonicMajor => "Pentatônica Maior",
            MusicalScale::PentatonicMinor => "Pentatônica Menor",
            MusicalScale::Blues => "Blues",
            MusicalScale::Dorian => "Dórico",
            MusicalScale::Mixolydian => "Mixolídio",
        }
    }

    pub fn intervals(&self) -> &'static [u8] {
        match self {
            MusicalScale::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
            MusicalScale::Major => &[0, 2, 4, 5, 7, 9, 11],
            MusicalScale::NaturalMinor => &[0, 2, 3, 5, 7, 8, 10],
            MusicalScale::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            MusicalScale::MelodicMinor => &[0, 2, 3, 5, 7, 9, 11],
            MusicalScale::PentatonicMajor => &[0, 2, 4, 7, 9],
            MusicalScale::PentatonicMinor => &[0, 3, 5, 7, 10],
            MusicalScale::Blues => &[0, 3, 5, 6, 7, 10],
            MusicalScale::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            MusicalScale::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
        }
    }

    pub fn is_in_scale(&self, root_key: u8, midi: u8) -> bool {
        if *self == MusicalScale::Chromatic {
            return true;
        }
        let note_semitone = (midi as i32 - root_key as i32).rem_euclid(12) as u8;
        self.intervals().contains(&note_semitone)
    }

    pub fn is_tonic(&self, root_key: u8, midi: u8) -> bool {
        (midi as i32 - root_key as i32).rem_euclid(12) == 0
    }
}

pub const ROOT_NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParameterTab {
    Timbre,
    VoicebankPitch,
    #[default]
    Dynamics,
    PitchDelta,
    Gender,
    Velocity,
    Breathiness,
    Modulation,
    Volume,
    Attack,
    Decay,
    EnvelopeFadeIn,
    EnvelopeFadeOut,
    EnvelopeCrossfade,
    VibratoLength,
    VibratoDepth,
    VibratoPeriod,
    Growl,
    Shape,
    // Tainah-rt acoustic flag expressions:
    Tension,
    Airiness,
    Warmth,
    AttackEdge,
    DeEsser,
    Saturation,
    Humanize,
    AdaptiveLarynx,
    Nasality,
    SingersFormant,
    Rhotic,
    VowelOpening,
    VowelFronting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContextMenuCategory {
    Selection,
    QuantizeGrade,
    LyricsPhonemes,
    Phonemizer,
    MusicalTransform,
    Expression,
    Transpose,
    AutoPitch,
    Vibrato,
}

pub struct PianoRollState {
    pub(crate) batch_tools: super::batch_tools::BatchToolState,
    pub timbre_drag: Option<Pos2>,
    pub timbre_changed: bool,
    pub timbre_automation_mode: bool,
    pub timbre_point_drag: Option<usize>,
    pub selected_note_index: Option<usize>,
    pub selected_note_indices: HashSet<usize>,
    pub active_part_index: Option<usize>,
    pub active_scale: MusicalScale,
    pub scale_root_key: u8,
    pub show_minimap: bool,
    pub minimap_height: f32,
    pub active_sounding_keys: HashSet<u8>,
    pub editing_lyric_index: Option<usize>,
    pub lyric_buffer: String,
    pub editing_phoneme_index: Option<(usize, usize)>,
    pub phoneme_buffer: String,
    pub phoneme_needs_select_all: bool,
    pub autocomplete_selected_idx: usize,
    pub autocomplete_cache_key: String,
    pub autocomplete_candidates: Vec<String>,
    pub playhead_ms: f64,
    pub is_playing: bool,
    pub px_per_ms: f32,
    pub row_height: f32,
    pub min_midi: u8,
    pub max_midi: u8,
    pub dragging_note_idx: Option<usize>,
    pub dragging_is_resize: bool,
    pub dragging_is_left_resize: bool,
    pub drag_start_pos: Option<Pos2>,
    pub note_drag_has_moved: bool,
    pub note_original_start_ms: f64,
    pub note_original_duration_ms: f64,
    pub note_original_midi: u8,
    pub note_original_states: Vec<(usize, f64, f64, u8)>,
    pub marquee_start: Option<Pos2>,
    pub marquee_current: Option<Pos2>,
    pub creating_note_idx: Option<usize>,
    pub active_tool: EditTool,
    pub chord_quality: crate::gui::types::ChordQuality,
    pub pitch_sub_tool: PitchSubTool,
    pub pitch_line_start: Option<(f64, f64)>, // (abs_time_ms, abs_midi)
    pub pitch_vibrato_gesture: Option<PitchVibratoGesture>,
    pub auto_scroll_mode: AutoScrollMode,
    pub default_note_duration_ms: f64,
    pub default_note_lyric: String,
    pub default_note_dynamics: f64,
    pub default_note_volume: f64,
    pub default_note_attack: f64,
    pub default_note_decay: f64,
    pub ui_animations_enabled: bool,
    pub ui_animation_speed: f32,
    pub ui_reduce_motion: bool,
    pub animation_quality_reduced: bool,
    pub vertical_pitch_follow: bool,
    pub vertical_follow_smoothing_ms: f32,
    pub horizontal_follow_smoothing_ms: f32,
    pub follow_cursor_pct: f32,
    pub follow_min_pct: f32,
    pub follow_max_pct: f32,
    pub pitch_follow_smoothed_midi: Option<f32>,
    pub is_scrubbing_ruler: bool,
    pub loop_enabled: bool,
    pub loop_start_ms: f64,
    pub loop_end_ms: f64,
    pub dragging_loop_pin_in: bool,
    pub dragging_loop_pin_out: bool,
    pub dragging_loop_window: bool,
    pub loop_window_drag_start_x: Option<f32>,
    pub loop_drag_initial_start_ms: f64,
    pub loop_drag_initial_end_ms: f64,
    pub show_annotations: bool,
    pub active_annotation_tool: crate::gui::types::AnnotationSubTool,
    pub active_annotation_color: [u8; 4],
    pub active_annotation_width: f32,
    pub active_drawing_stroke: Option<Vec<(f64, f64)>>,
    pub active_annotation_start: Option<(f64, f64)>,
    pub annotation_text: String,
    pub annotation_font_monospace: bool,
    pub annotation_font_size: f32,
    pub annotation_next_number: u32,
    pub annotation_countdown_bars: u8,
    pub annotation_erase_changed: bool,
    pub editing_text_annotation_id: Option<String>,
    pub editing_text_annotation_buffer: String,
    pub brush_last_painted_key_and_time: Option<(u8, f64)>,
    pub show_arrangement_view: bool,
    pub arrangement_height: f32,
    pub arrangement_zoom: f32,
    pub arrangement_follow_override: bool,
    pub is_maximized: bool,
    pub show_parameters_drawer: bool,
    pub drawer_height: f32,
    pub parameter_sidebar_width: f32,
    pub parameter_sidebar_drag_start: Option<()>,
    pub show_phoneme_ruler: bool,
    pub show_inspector: bool,
    pub selected_parameter: ParameterTab,
    pub request_undo: bool,
    pub request_redo: bool,
    pub request_cut: bool,
    pub request_copy: bool,
    pub request_paste: bool,
    pub request_batch_lyrics: bool,
    pub request_quantize_snap: bool,
    pub request_quantize_durations: bool,
    pub request_fix_overlaps: bool,
    pub request_legato: bool,
    pub request_clean_pitch_suffixes: bool,
    pub request_rephonemize: bool,
    pub request_rephonemize_note_indices: Option<Vec<usize>>,
    pub request_humanize: bool,
    pub request_invert_retrograde: bool,
    pub request_invert_intervals: bool,
    pub request_select_overlapping: bool,
    pub request_select_out_of_scale: bool,
    pub request_autopitch_all: bool,
    pub request_autopitch_window: bool,
    pub request_export_selection_audio: bool,
    pub request_clear_selected_render_cache: bool,
    pub horizontal_scroll_offset: f32,
    pub vertical_scroll_offset: f32,
    /// Arrangement is a separate viewport: playback follow in the piano roll
    /// must never seize its timeline while the user is editing tracks.
    pub arrangement_horizontal_scroll_offset: f32,
    pub arrangement_vertical_scroll_offset: f32,
    pub arrangement_drag_track: Option<usize>,
    pub arrangement_track_meters: Vec<ArrangementMeterState>,
    /// Horizontal offset captured when a minimap viewport drag begins.
    pub minimap_drag_scroll_origin: Option<f32>,
    pub minimap_drag_pointer_origin: Option<f32>,
    pub minimap_navigation_active: bool,
    pub horizontal_follow_user_override: bool,
    pub vertical_follow_user_override: bool,
    pub initial_scrolled: bool,
    pub properties_window_for_note: Option<usize>,
    pub(crate) property_edit_snapshot: Option<(usize, UNote)>,
    pub(crate) property_project_snapshot: Option<Box<crate::project::model::UProject>>,
    pub context_menu_note_idx: Option<usize>,
    pub context_menu_pos: Option<Pos2>,
    pub context_menu_hovered_category: Option<ContextMenuCategory>,
    /// Screen-space rectangle of the category currently anchoring the flyout.
    pub context_menu_category_anchor: Option<Rect>,
    /// Screen-space hit area of the open flyout, used to keep it alive while
    /// the pointer travels from the category to its submenu.
    pub context_menu_flyout_rect: Option<Rect>,
    pub dragging_envelope_pt: Option<(usize, usize)>, // (note_idx, pt_idx)
    /// Per-phoneme P1-P5 drag: (note_idx, phoneme_idx, point_idx).
    pub dragging_phoneme_envelope_pt: Option<(usize, usize, usize)>,
    pub dragging_pitch_pt: Option<(usize, usize)>, // (note_idx, pt_idx)
    pub continuous_edit_dirty: bool,
    pub lyric_needs_select_all: bool,
    /// High-resolution audio peak envelope: (time_ms, min_amplitude, max_amplitude) in range [-1.0, 1.0]
    pub rendered_waveform_peaks: Vec<(f32, f32, f32)>,
    pub waveform_rendering: bool,
    pub show_envelope_handles: bool,
    pub vibrato_popover_note_idx: Option<usize>,
    pub phoneme_cache: Vec<String>,
    pub note_phonemes_cache: Vec<Vec<CachedPhoneme>>,
    pub oto_consonant_cache: Vec<f64>,
    pub oto_preutter_cache: Vec<f64>,
    pub oto_overlap_cache: Vec<f64>,
    pub phoneme_cache_hash: u64,
    pub(super) phoneme_cache_context_hash: u64,
    pub(super) phoneme_cache_notes: Vec<UNote>,
    pub pitch_brush_raw_stroke: Vec<(f64, f64)>, // (abs_time_ms, abs_midi)
    /// Blend applied by the interactive pitch smoother (0 = none, 1 = full).
    pub pitch_smooth_intensity: f32,
    pub dragging_phoneme_handle: Option<(usize, u8, f32, f64)>,
    pub dragging_note_consonant: Option<(usize, f32, f64, bool)>,
    pub dragging_subphoneme_boundary: Option<(usize, usize, f32, f64)>,
    /// DiffSinger phone onset drag: (note index, phone index, starting offset).
    pub dragging_diffsinger_phone_onset: Option<(usize, usize, f64)>,
    pub right_click_reset_active: bool,
    pub shift_locked_drawer_norm: Option<f64>,
    pub is_middle_panning: bool,
    pub show_waveform_area: bool,
    pub is_edge_autoscrolling: bool,
    pub is_dragging_in_drawer: bool,
    pub auto_cut: bool,
}

pub fn smooth_pitch_points(raw_points: &[(f64, f64)]) -> Vec<UPitchBendPoint> {
    if raw_points.is_empty() {
        return Vec::new();
    }

    // Pointer samples are not guaranteed to arrive in chronological order:
    // the user may draw from right to left.  Smoothing an unsorted stroke can
    // create a large backward segment and an apparent loop in the curve.
    let mut normalized = raw_points.to_vec();
    normalized.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut ordered: Vec<(f64, f64)> = Vec::with_capacity(normalized.len());
    for (time, cents) in normalized {
        let cents = cents.clamp(-2400.0, 2400.0);
        if let Some(last) = ordered.last_mut() {
            if (last.0 - time).abs() < 0.001 {
                last.1 = (last.1 + cents) * 0.5;
                continue;
            }
        }
        ordered.push((time, cents));
    }

    if ordered.is_empty() {
        return Vec::new();
    }
    if ordered.len() <= 2 {
        return ordered
            .iter()
            .map(|&(t, c)| UPitchBendPoint {
                time_offset_ms: t,
                pitch_offset_cents: c,
                shape: "s".to_string(),
            })
            .collect();
    }

    let n = ordered.len();
    let mut smoothed = Vec::with_capacity(n);
    let kernel = [0.06136, 0.24477, 0.38774, 0.24477, 0.06136]; // 5-tap Gaussian kernel

    for i in 0..n {
        let t_center = ordered[i].0;
        let mut weighted_cents = 0.0;
        let mut weight_sum = 0.0;

        for (k_idx, &weight) in kernel.iter().enumerate() {
            let offset = k_idx as isize - 2;
            let sample_idx = (i as isize + offset).clamp(0, n as isize - 1) as usize;
            weighted_cents += ordered[sample_idx].1 * weight;
            weight_sum += weight;
        }

        let smoothed_cents = if weight_sum > 0.0 {
            weighted_cents / weight_sum
        } else {
            raw_points[i].1
        };

        smoothed.push((t_center, smoothed_cents));
    }

    let mut relaxed = Vec::with_capacity(n);
    for i in 0..n {
        let prev = smoothed[i.saturating_sub(1)].1;
        let curr = smoothed[i].1;
        let next = smoothed[(i + 1).min(n - 1)].1;
        relaxed.push((smoothed[i].0, (prev + curr * 2.0 + next) * 0.25));
    }

    let mut result: Vec<UPitchBendPoint> = Vec::new();
    let min_spacing_ms = 18.0;

    for (t, c) in relaxed {
        if let Some(last) = result.last() {
            if (t - last.time_offset_ms).abs() < min_spacing_ms {
                continue;
            }
        }
        result.push(UPitchBendPoint {
            time_offset_ms: t,
            pitch_offset_cents: c,
            shape: "s".to_string(),
        });
    }

    result
}

/// Canonical pitch point shapes used by the OpenUtau-style point editor.
/// Keep the persisted representation as strings so existing Kamafeu projects
/// and exporters remain compatible.
pub fn canonical_pitch_shape(shape: &str) -> &'static str {
    match shape.to_ascii_lowercase().as_str() {
        "l" | "linear" => "l",
        "i" | "j" | "easein" | "ease-in" => "i",
        "o" | "r" | "easeout" | "ease-out" => "o",
        "sp" | "spline" | "h" | "hermite" | "cubic" => "sp",
        _ => "io",
    }
}

/// Insert one explicit point and return its sorted index.
///
/// OpenUtau edits the curve as a sequence of explicit points instead of
/// storing a sampled brush stroke. This helper deliberately does no smoothing
/// or simplification: the point the user created is the point we persist.
pub fn insert_pitch_point(note: &mut UNote, time_offset_ms: f64, pitch_offset_cents: f64) -> usize {
    note.pitch_bend.points.push(UPitchBendPoint {
        time_offset_ms,
        pitch_offset_cents: pitch_offset_cents.clamp(-2400.0, 2400.0),
        shape: "io".to_string(),
    });
    note.pitch_bend.points.sort_by(|left, right| {
        left.time_offset_ms
            .partial_cmp(&right.time_offset_ms)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    note.pitch_bend
        .points
        .iter()
        .position(|point| {
            (point.time_offset_ms - time_offset_ms).abs() < 1e-6
                && (point.pitch_offset_cents - pitch_offset_cents).abs() < 1e-6
        })
        .unwrap_or_else(|| note.pitch_bend.points.len().saturating_sub(1))
}

impl PianoRollState {
    pub fn update_arrangement_meter(&mut self, track_count: usize, track_index: usize, level: f32) {
        self.arrangement_track_meters
            .resize(track_count, ArrangementMeterState::default());
        if let Some(meter) = self.arrangement_track_meters.get_mut(track_index) {
            let level = level.clamp(0.0, 1.0);
            meter.level = meter.level * 0.64 + level * 0.36;
            meter.peak = (meter.peak - 0.012).max(meter.level).clamp(0.0, 1.0);
        }
    }

    pub fn decay_arrangement_meters(&mut self, track_count: usize) {
        self.arrangement_track_meters
            .resize(track_count, ArrangementMeterState::default());
        for meter in &mut self.arrangement_track_meters {
            meter.level = (meter.level - 0.06).max(0.0);
            meter.peak = (meter.peak - 0.018).max(meter.level).max(0.0);
        }
    }

    pub fn update_rendered_waveform(
        &mut self,
        samples: &[f32],
        sample_rate: u32,
        channels: u16,
        start_offset_ms: f64,
    ) {
        self.rendered_waveform_peaks =
            waveform_buckets(samples, sample_rate, channels, start_offset_ms);
        self.rendered_waveform_peaks.shrink_to_fit();
    }

    pub fn merge_rendered_waveform(
        &mut self,
        samples: &[f32],
        sample_rate: u32,
        channels: u16,
        start_offset_ms: f64,
    ) {
        let chunk_peaks = waveform_buckets(samples, sample_rate, channels, start_offset_ms);
        if chunk_peaks.is_empty() {
            return;
        }

        // Chunks may start and end in the middle of a bucket. Merge by the
        // absolute bucket timestamp instead of replacing a timestamp range.
        // This keeps one stable grid across page boundaries and preserves the
        // strongest peak when a bucket is delivered in multiple chunks.
        let mut merged = std::collections::BTreeMap::<i64, (f32, f32)>::new();
        for &(time, min, max) in &self.rendered_waveform_peaks {
            let bucket = waveform_bucket_index(time as f64);
            merged.insert(bucket, (min, max));
        }
        for &(time, min, max) in &chunk_peaks {
            let bucket = waveform_bucket_index(time as f64);
            let entry = merged.entry(bucket).or_insert((min, max));
            entry.0 = entry.0.min(min);
            entry.1 = entry.1.max(max);
        }
        self.rendered_waveform_peaks = merged
            .into_iter()
            .map(|(bucket, (min, max))| (waveform_bucket_time(bucket), min, max))
            .collect();
    }

    pub fn append_rendered_waveform(
        &mut self,
        samples: &[f32],
        sample_rate: u32,
        channels: u16,
        start_offset_ms: f64,
    ) {
        self.merge_rendered_waveform(samples, sample_rate, channels, start_offset_ms);
    }

    pub fn waveform_min_max_at(&self, time_ms: f32) -> Option<(f32, f32)> {
        let first = self.rendered_waveform_peaks.first()?.0;
        let last = self.rendered_waveform_peaks.last()?.0;
        if time_ms < first || time_ms > last {
            return None;
        }
        let index = match self
            .rendered_waveform_peaks
            .binary_search_by(|(time, _, _)| {
                time.partial_cmp(&time_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            }) {
            Ok(index) => index,
            Err(index) => index,
        };
        if index == 0 {
            let p = self.rendered_waveform_peaks[0];
            return Some((p.1, p.2));
        }
        if index >= self.rendered_waveform_peaks.len() {
            return self
                .rendered_waveform_peaks
                .last()
                .map(|(_, min_v, max_v)| (*min_v, *max_v));
        }
        let (t0, min0, max0) = self.rendered_waveform_peaks[index - 1];
        let (t1, min1, max1) = self.rendered_waveform_peaks[index];
        if (t1 - t0).abs() < f32::EPSILON {
            return Some((min0, max0));
        }
        let frac = ((time_ms - t0) / (t1 - t0)).clamp(0.0, 1.0);
        let min_v = min0 + frac * (min1 - min0);
        let max_v = max0 + frac * (max1 - max0);
        Some((min_v, max_v))
    }

    /// Peak envelope covering the complete time interval represented by one
    /// screen pixel. Sampling only the center point loses transients whenever
    /// the timeline is zoomed out.
    pub fn waveform_min_max_between(&self, start_ms: f32, end_ms: f32) -> Option<(f32, f32)> {
        if self.rendered_waveform_peaks.is_empty() || end_ms < start_ms {
            return None;
        }
        let waveform_start = self.rendered_waveform_peaks.first()?.0;
        let waveform_end = self.rendered_waveform_peaks.last()?.0;
        if end_ms < waveform_start || start_ms > waveform_end {
            return None;
        }
        let first = self
            .rendered_waveform_peaks
            .partition_point(|(time, _, _)| *time < start_ms)
            .saturating_sub(1);
        let end = self
            .rendered_waveform_peaks
            .partition_point(|(time, _, _)| *time <= end_ms)
            .max(first + 1)
            .min(self.rendered_waveform_peaks.len());
        let (mut min_value, mut max_value) = (1.0f32, -1.0f32);
        for &(_, min, max) in &self.rendered_waveform_peaks[first..end] {
            min_value = min_value.min(min);
            max_value = max_value.max(max);
        }
        (max_value >= min_value).then_some((min_value, max_value))
    }

    pub fn waveform_display_peak(&self) -> f32 {
        self.rendered_waveform_peaks
            .iter()
            .map(|(_, min, max)| min.abs().max(max.abs()))
            .fold(0.0f32, f32::max)
    }

    pub fn waveform_amplitude_at(&self, time_ms: f32) -> Option<f32> {
        self.waveform_min_max_at(time_ms)
            .map(|(min_v, max_v)| min_v.abs().max(max_v.abs()))
    }
}

fn waveform_cache_resolution_cell() -> &'static RwLock<u32> {
    static RESOLUTION: OnceLock<RwLock<u32>> = OnceLock::new();
    RESOLUTION.get_or_init(|| RwLock::new(2))
}

fn waveform_cache_resolution() -> u32 {
    waveform_cache_resolution_cell()
        .read()
        .map(|value| (*value).clamp(1, 8))
        .unwrap_or(2)
}

pub fn set_waveform_cache_resolution(resolution: u32) {
    if let Ok(mut value) = waveform_cache_resolution_cell().write() {
        *value = resolution.clamp(1, 8);
    }
}

impl Default for PianoRollState {
    fn default() -> Self {
        Self {
            timbre_drag: None,
            timbre_changed: false,
            batch_tools: super::batch_tools::BatchToolState::default(),
            timbre_automation_mode: false,
            timbre_point_drag: None,
            selected_note_index: None,
            selected_note_indices: HashSet::new(),
            active_part_index: None,
            active_scale: MusicalScale::Chromatic,
            scale_root_key: 0,
            show_minimap: true,
            minimap_height: 22.0,
            active_sounding_keys: HashSet::new(),
            editing_lyric_index: None,
            lyric_buffer: String::new(),
            lyric_needs_select_all: false,
            editing_phoneme_index: None,
            phoneme_buffer: String::new(),
            phoneme_needs_select_all: false,
            autocomplete_selected_idx: 0,
            autocomplete_cache_key: String::new(),
            autocomplete_candidates: Vec::new(),
            playhead_ms: 0.0,
            is_playing: false,
            px_per_ms: 0.25,
            row_height: 22.0,
            min_midi: 36,
            max_midi: 96,
            dragging_note_idx: None,
            dragging_is_resize: false,
            dragging_is_left_resize: false,
            drag_start_pos: None,
            note_drag_has_moved: false,
            note_original_start_ms: 0.0,
            note_original_duration_ms: 0.0,
            note_original_midi: 60,
            note_original_states: Vec::new(),
            marquee_start: None,
            marquee_current: None,
            creating_note_idx: None,
            active_tool: EditTool::Pointer,
            chord_quality: crate::gui::types::ChordQuality::Major,
            pitch_sub_tool: PitchSubTool::Freehand,
            pitch_line_start: None,
            pitch_vibrato_gesture: None,
            auto_scroll_mode: AutoScrollMode::PageScroll,
            default_note_duration_ms: 480.0,
            default_note_lyric: "ka".to_string(),
            default_note_dynamics: 0.0,
            default_note_volume: 100.0,
            default_note_attack: 100.0,
            default_note_decay: 0.0,
            ui_animations_enabled: true,
            ui_animation_speed: 1.0,
            ui_reduce_motion: false,
            animation_quality_reduced: false,
            vertical_pitch_follow: false,
            vertical_follow_smoothing_ms: 80.0,
            horizontal_follow_smoothing_ms: 120.0,
            follow_cursor_pct: 30.0,
            follow_min_pct: 8.0,
            follow_max_pct: 92.0,
            pitch_follow_smoothed_midi: None,
            is_scrubbing_ruler: false,
            loop_enabled: false,
            loop_start_ms: 0.0,
            loop_end_ms: 8000.0,
            dragging_loop_pin_in: false,
            dragging_loop_pin_out: false,
            dragging_loop_window: false,
            loop_window_drag_start_x: None,
            loop_drag_initial_start_ms: 0.0,
            loop_drag_initial_end_ms: 8000.0,
            show_annotations: true,
            active_annotation_tool: crate::gui::types::AnnotationSubTool::Pen,
            active_annotation_color: [255, 140, 60, 220],
            active_annotation_width: 2.5,
            active_drawing_stroke: None,
            active_annotation_start: None,
            annotation_text: "Anotação".to_string(),
            annotation_font_monospace: false,
            annotation_font_size: 14.0,
            annotation_next_number: 1,
            annotation_countdown_bars: 4,
            annotation_erase_changed: false,
            editing_text_annotation_id: None,
            editing_text_annotation_buffer: String::new(),
            brush_last_painted_key_and_time: None,
            show_arrangement_view: false,
            arrangement_height: 95.0,
            arrangement_zoom: 0.05,
            arrangement_follow_override: false,
            is_maximized: false,
            show_parameters_drawer: false,
            drawer_height: 120.0,
            parameter_sidebar_width: 178.0,
            parameter_sidebar_drag_start: None,
            show_phoneme_ruler: false,
            show_inspector: false,
            selected_parameter: ParameterTab::Dynamics,
            request_undo: false,
            request_redo: false,
            request_cut: false,
            request_copy: false,
            request_paste: false,
            request_batch_lyrics: false,
            request_quantize_snap: false,
            request_quantize_durations: false,
            request_fix_overlaps: false,
            request_legato: false,
            request_clean_pitch_suffixes: false,
            request_rephonemize: false,
            request_rephonemize_note_indices: None,
            request_humanize: false,
            request_invert_retrograde: false,
            request_invert_intervals: false,
            request_select_overlapping: false,
            request_select_out_of_scale: false,
            request_autopitch_all: false,
            request_autopitch_window: false,
            request_export_selection_audio: false,
            request_clear_selected_render_cache: false,
            horizontal_scroll_offset: 0.0,
            vertical_scroll_offset: 0.0,
            arrangement_horizontal_scroll_offset: 0.0,
            arrangement_vertical_scroll_offset: 0.0,
            arrangement_drag_track: None,
            arrangement_track_meters: Vec::new(),
            minimap_drag_scroll_origin: None,
            minimap_drag_pointer_origin: None,
            minimap_navigation_active: false,
            horizontal_follow_user_override: false,
            vertical_follow_user_override: false,
            initial_scrolled: false,
            properties_window_for_note: None,
            property_edit_snapshot: None,
            property_project_snapshot: None,
            context_menu_note_idx: None,
            context_menu_pos: None,
            context_menu_hovered_category: None,
            context_menu_category_anchor: None,
            context_menu_flyout_rect: None,
            dragging_envelope_pt: None,
            dragging_phoneme_envelope_pt: None,
            dragging_pitch_pt: None,
            continuous_edit_dirty: false,
            rendered_waveform_peaks: Vec::new(),
            waveform_rendering: false,
            show_envelope_handles: false,
            vibrato_popover_note_idx: None,
            phoneme_cache: Vec::new(),
            note_phonemes_cache: Vec::new(),
            oto_consonant_cache: Vec::new(),
            oto_preutter_cache: Vec::new(),
            oto_overlap_cache: Vec::new(),
            phoneme_cache_hash: 0,
            phoneme_cache_context_hash: 0,
            phoneme_cache_notes: Vec::new(),
            pitch_brush_raw_stroke: Vec::new(),
            pitch_smooth_intensity: 0.30,
            dragging_phoneme_handle: None,
            dragging_note_consonant: None,
            dragging_subphoneme_boundary: None,
            dragging_diffsinger_phone_onset: None,
            right_click_reset_active: false,
            shift_locked_drawer_norm: None,
            is_middle_panning: false,
            show_waveform_area: true,
            is_edge_autoscrolling: false,
            is_dragging_in_drawer: false,
            auto_cut: true,
        }
    }
}

pub fn apply_snap(val_ms: f64, snap: GridSnapOption, bpm: f64) -> f64 {
    apply_snap_with_zoom(val_ms, snap, bpm, 0.25)
}

pub fn apply_snap_with_zoom(val_ms: f64, snap: GridSnapOption, bpm: f64, px_per_ms: f32) -> f64 {
    if let Some(step) = snap.step_ms_with_zoom(bpm, px_per_ms) {
        (val_ms / step).round() * step
    } else {
        val_ms
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoPitchStyle {
    Natural,
    Expressive,
    SmoothPop,
    RockPower,
    RnBSoul,
    HardTune,
    AcousticFolk,
    LyricalOpera,
}

pub fn apply_autopitch_to_selection(
    notes: &mut [UNote],
    selection: &HashSet<usize>,
    style: AutoPitchStyle,
) {
    if notes.is_empty() {
        return;
    }

    let (preset, dyn_shaping, breath, cvel, atk_dec) = match style {
        AutoPitchStyle::Natural => (
            crate::dsp::AutoPitchPreset::NaturalPop,
            false,
            false,
            false,
            false,
        ),
        AutoPitchStyle::Expressive => (
            crate::dsp::AutoPitchPreset::BalladExpressive,
            true,
            true,
            false,
            true,
        ),
        AutoPitchStyle::SmoothPop => (
            crate::dsp::AutoPitchPreset::JPopAnime,
            true,
            false,
            true,
            true,
        ),
        AutoPitchStyle::RockPower => (
            crate::dsp::AutoPitchPreset::RockPower,
            true,
            false,
            true,
            true,
        ),
        AutoPitchStyle::RnBSoul => (crate::dsp::AutoPitchPreset::RnBSoul, true, true, true, true),
        AutoPitchStyle::HardTune => (
            crate::dsp::AutoPitchPreset::HardTuneModern,
            true,
            false,
            true,
            true,
        ),
        AutoPitchStyle::AcousticFolk => (
            crate::dsp::AutoPitchPreset::FolkAcoustic,
            true,
            true,
            false,
            true,
        ),
        AutoPitchStyle::LyricalOpera => (
            crate::dsp::AutoPitchPreset::LyricalOpera,
            true,
            false,
            false,
            true,
        ),
    };

    let options = crate::dsp::AutoPitchOptions {
        preset,
        intensity: 1.0,
        enable_attack_scoop: true,
        enable_overshoot: true,
        enable_release_drop: true,
        enable_vibrato: true,
        enable_dynamics_shaping: dyn_shaping,
        enable_breathiness: breath,
        enable_consonant_velocity: cvel,
        enable_attack_decay: atk_dec,
        portamento_speed_ms: 0.0,
        vibrato_depth_mult: 1.0,
        vibrato_period_mult: 1.0,
        expression_amount: 1.0,
    };

    let sel_vec: Option<Vec<usize>> = if selection.is_empty() {
        None
    } else {
        Some(selection.iter().copied().collect())
    };

    crate::dsp::AutoPitchEngine::apply_to_notes(notes, sel_vec.as_deref(), &options);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autocomplete_uses_and_replaces_only_the_phoneme_after_a_separator() {
        for lyric in ["- aa.d ih", "- aa,d ih", "- aa;d ih"] {
            assert_eq!(active_phoneme_query(lyric), "d ih");
            let separator = lyric
                .chars()
                .find(|character| PHONEME_SEPARATORS.contains(character))
                .unwrap();
            assert_eq!(
                replace_active_phoneme(lyric, "d ih D4"),
                format!("- aa{separator}d ih D4")
            );
        }
        assert_eq!(active_phoneme_query("- aa."), "");
        assert_eq!(replace_active_phoneme("- aa. ", "d ih"), "- aa. d ih");
    }

    #[test]
    fn progressive_chunks_extend_waveform_without_repeating_last_peak() {
        let mut state = PianoRollState::default();
        state.update_rendered_waveform(&vec![0.5; 100], 1_000, 1, 0.0);
        state.append_rendered_waveform(&vec![0.25; 100], 1_000, 1, 100.0);

        assert_eq!(state.waveform_amplitude_at(50.0), Some(0.5));
        assert_eq!(state.waveform_amplitude_at(150.0), Some(0.25));
        assert_eq!(state.waveform_amplitude_at(250.0), None);
    }

    #[test]
    fn timeline_screen_mapping_is_shared_by_scrolled_lanes() {
        let left = 120.0;
        let px_per_ms = 0.25;
        let scroll = 500.0;

        assert_eq!(
            timeline_time_to_screen_x(left, 2_000.0, px_per_ms, scroll),
            120.0
        );
        assert_eq!(
            timeline_time_to_screen_x(left, 2_400.0, px_per_ms, scroll),
            220.0
        );
    }

    #[test]
    fn bottom_lanes_use_the_ruler_origin_instead_of_their_layout_rect() {
        let ruler_left = 14.0;
        let keyboard_width = 62.0;
        let lower_layout_left = 84.0; // Includes an egui item-spacing offset.
        let timeline_left = timeline_content_left(ruler_left, keyboard_width);

        assert_eq!(timeline_left, 76.0);
        assert_ne!(timeline_left, lower_layout_left);
        assert_eq!(
            timeline_time_to_screen_x(timeline_left, 2_000.0, 0.25, 125.0),
            451.0
        );
    }

    #[test]
    fn visible_time_range_uses_the_same_scroll_for_footer_and_notes() {
        let viewport = Rect::from_min_max(Pos2::new(76.0, 0.0), Pos2::new(276.0, 40.0));
        for px_per_ms in [0.05, 0.25, 1.0] {
            let range = timeline_visible_time_range(viewport, 76.0, px_per_ms, 125.0).unwrap();
            let expected_start = 125.0 / px_per_ms as f64;
            let expected_end = (125.0 + 200.0) / px_per_ms as f64;

            assert!((range.0 - expected_start).abs() < 0.01);
            assert!((range.1 - expected_end).abs() < 0.01);
            assert!(
                (timeline_time_to_screen_x(76.0, range.0, px_per_ms, 125.0) - viewport.min.x).abs()
                    < 0.01
            );
            assert!(
                (timeline_time_to_screen_x(76.0, range.1, px_per_ms, 125.0) - viewport.max.x).abs()
                    < 0.01
            );
        }
    }

    #[test]
    fn visible_time_range_rejects_empty_viewports_and_invalid_zoom() {
        let empty = Rect::from_min_max(Pos2::new(10.0, 10.0), Pos2::new(10.0, 20.0));
        assert_eq!(timeline_visible_time_range(empty, 0.0, 0.25, 0.0), None);

        let viewport = Rect::from_min_max(Pos2::new(10.0, 0.0), Pos2::new(20.0, 10.0));
        assert_eq!(timeline_visible_time_range(viewport, 0.0, 0.0, 0.0), None);
    }

    #[test]
    fn progressive_chunks_share_absolute_buckets_at_boundaries() {
        let mut state = PianoRollState::default();
        // Both chunks fit in the smallest supported 1 ms bucket, regardless
        // of the resolution configured by other editor tests in this process.
        // The second chunk must merge into bucket 0, not create a new point.
        state.merge_rendered_waveform(&[0.2, 0.2], 44_100, 1, 0.0);
        state.merge_rendered_waveform(&[-0.8], 44_100, 1, 1000.0 / 44_100.0);

        assert_eq!(state.rendered_waveform_peaks.len(), 1);
        assert_eq!(state.rendered_waveform_peaks[0].0, 0.0);
        assert_eq!(state.rendered_waveform_peaks[0].1, -0.8);
        assert_eq!(state.rendered_waveform_peaks[0].2, 0.2);
    }

    #[test]
    fn duplicate_progressive_chunk_does_not_duplicate_buckets() {
        let mut state = PianoRollState::default();
        state.merge_rendered_waveform(&[0.5; 4], 1_000, 1, 0.0);
        let first = state.rendered_waveform_peaks.clone();
        state.merge_rendered_waveform(&[0.5; 4], 1_000, 1, 0.0);

        assert_eq!(state.rendered_waveform_peaks, first);
    }

    #[test]
    fn waveform_rejects_zero_channel_chunks_instead_of_treating_them_as_mono() {
        let mut state = PianoRollState::default();
        state.merge_rendered_waveform(&[0.8, -0.8], 1_000, 0, 0.0);
        assert!(state.rendered_waveform_peaks.is_empty());
    }

    #[test]
    fn pitch_brush_normalizes_reverse_strokes_without_an_endpoint_jump() {
        let points =
            smooth_pitch_points(&[(120.0, 0.0), (80.0, 300.0), (40.0, 0.0), (40.0, 900.0)]);

        assert!(!points.is_empty());
        assert!(points
            .windows(2)
            .all(|pair| { pair[0].time_offset_ms < pair[1].time_offset_ms }));
        assert!(points
            .iter()
            .all(|point| point.pitch_offset_cents.abs() <= 2400.0));
        assert!(points
            .last()
            .is_none_or(|point| (point.time_offset_ms - 120.0).abs() < 0.001));
    }

    #[test]
    fn openutau_pitch_point_insertion_keeps_the_authored_point_and_order() {
        let mut note = UNote::new("a", "C4", 0.0, 480.0);
        note.pitch_bend.points = vec![
            UPitchBendPoint {
                time_offset_ms: 0.0,
                pitch_offset_cents: 0.0,
                shape: "io".to_string(),
            },
            UPitchBendPoint {
                time_offset_ms: 300.0,
                pitch_offset_cents: 0.0,
                shape: "io".to_string(),
            },
        ];

        let index = insert_pitch_point(&mut note, 120.0, 275.0);

        assert_eq!(index, 1);
        assert_eq!(note.pitch_bend.points[index].time_offset_ms, 120.0);
        assert_eq!(note.pitch_bend.points[index].pitch_offset_cents, 275.0);
        assert!(note
            .pitch_bend
            .points
            .windows(2)
            .all(|pair| pair[0].time_offset_ms <= pair[1].time_offset_ms));
    }

    #[test]
    fn pitch_point_insertion_preserves_vibrato_parameters() {
        let mut note = UNote::new("a", "C4", 0.0, 480.0);
        note.vibrato.length_pct = 65.0;
        note.vibrato.depth_cents = 54.0;
        note.vibrato.period_ms = 160.0;
        let original_vibrato = note.vibrato.clone();

        insert_pitch_point(&mut note, 120.0, 275.0);

        assert_eq!(note.vibrato.length_pct, original_vibrato.length_pct);
        assert_eq!(note.vibrato.depth_cents, original_vibrato.depth_cents);
        assert_eq!(note.vibrato.period_ms, original_vibrato.period_ms);
    }

    #[test]
    fn openutau_pitch_shapes_are_normalized_without_changing_the_file_model() {
        assert_eq!(canonical_pitch_shape("s"), "io");
        assert_eq!(canonical_pitch_shape("linear"), "l");
        assert_eq!(canonical_pitch_shape("ease-in"), "i");
        assert_eq!(canonical_pitch_shape("r"), "o");
        assert_eq!(canonical_pitch_shape("hermite"), "sp");
    }

    #[test]
    fn vibrato_gesture_changes_only_vibrato_and_maps_span_to_tail_length() {
        let mut note = UNote::new("a", "C4", 100.0, 500.0);
        note.vibrato.period_ms = 180.0;
        note.pitch_bend.points.push(UPitchBendPoint {
            time_offset_ms: 120.0,
            pitch_offset_cents: 35.0,
            shape: "s".to_string(),
        });
        let original_pitch = note.pitch_bend.points.clone();

        let gesture = PitchVibratoGesture {
            note_index: 0,
            start_time_ms: 250.0,
            current_time_ms: 500.0,
            start_pitch_midi: 60.0,
            current_pitch_midi: 60.42,
        };
        assert!(apply_pitch_vibrato_gesture(&mut note, gesture));

        assert!((note.vibrato.length_pct - 50.0).abs() < 0.01);
        assert!((note.vibrato.depth_cents - 42.0).abs() < 0.01);
        assert_eq!(note.vibrato.period_ms, 180.0);
        assert_eq!(note.pitch_bend.points, original_pitch);
    }

    #[test]
    fn vibrato_gesture_rejects_zero_length_without_mutating_pitch() {
        let mut note = UNote::new("a", "C4", 0.0, 500.0);
        let original_vibrato = note.vibrato.clone();
        let gesture = PitchVibratoGesture {
            note_index: 0,
            start_time_ms: 200.0,
            current_time_ms: 200.0,
            start_pitch_midi: 60.0,
            current_pitch_midi: 60.5,
        };

        assert!(!apply_pitch_vibrato_gesture(&mut note, gesture));
        assert_eq!(note.vibrato.length_pct, original_vibrato.length_pct);
        assert!(note.pitch_bend.points.is_empty());
    }

    #[test]
    fn test_parameter_tab_reset_defaults() {
        let mut note = crate::project::model::UNote::new("a", "C4", 0.0, 480.0);
        note.expressions.dynamics = 45.0;
        note.expressions.gender = -30.0;
        note.expressions.volume = 150.0;
        note.vibrato.length_pct = 75.0;

        // Reset Dynamics
        note.expressions.dynamics = 0.0;
        assert_eq!(note.expressions.dynamics, 0.0);

        // Reset Gender
        note.expressions.gender = 0.0;
        assert_eq!(note.expressions.gender, 0.0);

        // Reset Volume
        note.expressions.volume = 100.0;
        assert_eq!(note.expressions.volume, 100.0);

        // Reset Vibrato
        note.vibrato.length_pct = 0.0;
        assert_eq!(note.vibrato.length_pct, 0.0);
    }
}
