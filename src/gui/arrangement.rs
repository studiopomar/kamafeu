pub mod horizontal;
pub mod vertical;
use crate::gui::piano_roll::state::ArrangementMeterState;
use crate::gui::theme::ThemeConfig;
use crate::project::model::{UTrack, UVoicePart, UWavePart};
use crate::project::SharedVec;
use eframe::egui::{self, Color32, Pos2, Rect, Rounding, Stroke, Vec2};
pub use horizontal::draw_arrangement_view;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Shared parameter and mutation context for both horizontal and vertical
/// arrangement views, eliminating 20+ argument lists and keeping track/part
/// creation, selection, and i18n behavior aligned.
pub struct ArrangementContext<'a> {
    pub theme: &'a ThemeConfig,
    pub tracks: &'a mut SharedVec<UTrack>,
    pub parts: &'a mut SharedVec<UVoicePart>,
    pub wave_parts: &'a mut SharedVec<UWavePart>,
    pub active_track_index: &'a mut usize,
    pub active_part_index: &'a mut Option<usize>,
    pub playhead_ms: &'a mut f64,
    pub px_per_ms: &'a mut f32,
    pub bpm: f64,
    pub horizontal_scroll_offset: &'a mut f32,
    pub vertical_scroll_offset: &'a mut f32,
    pub horizontal_follow_user_override: &'a mut bool,
    pub drag_track: &'a mut Option<usize>,
    pub track_meters: &'a mut Vec<ArrangementMeterState>,
    pub is_playing: bool,
    pub fx_rack_dialog_state: &'a mut crate::gui::fx_rack_dialog::FxRackDialogState,
    pub lang: crate::config::AppLanguage,
    pub master_fx: &'a mut crate::audio::FxRackConfig,
    pub available_singers: &'a [crate::oto::SingerInfo],
    pub singer_to_activate: &'a mut Option<(usize, String, Option<std::path::PathBuf>)>,
}

impl<'a> ArrangementContext<'a> {
    /// Creates a new vocal track with an initial voice part, resizing track
    /// meters and selecting both the new track and the new part.
    pub fn add_vocal_track(&mut self) -> usize {
        let new_idx = self.tracks.len();
        self.tracks.push(UTrack {
            name: format!("Track {}", new_idx + 1),
            singer: self.lang.tr("Cantor Padrão", "Default Singer").to_string(),
            volume_db: 0.0,
            pan: 0.0,
            mute: false,
            solo: false,
            ..UTrack::default()
        });
        self.track_meters
            .resize(self.tracks.len(), ArrangementMeterState::default());
        self.parts.push(UVoicePart::new(
            format!("{} {}", self.lang.tr("Parte", "Part"), new_idx + 1),
            new_idx,
        ));
        *self.active_part_index = Some(self.parts.len() - 1);
        *self.active_track_index = new_idx;
        new_idx
    }

    /// Creates a new voice part on `track_index` at `position_ms` with
    /// `duration_ms`, selecting the track and new part.
    pub fn add_voice_part(
        &mut self,
        track_index: usize,
        position_ms: f64,
        duration_ms: f64,
    ) -> usize {
        let mut part = UVoicePart::new(
            format!("{} {}", self.lang.tr("Parte", "Part"), self.parts.len() + 1),
            track_index,
        );
        part.position_ms = position_ms.max(0.0);
        part.duration_ms = duration_ms.max(0.0);
        self.parts.push(part);
        let part_idx = self.parts.len() - 1;
        *self.active_track_index = track_index.min(self.tracks.len().saturating_sub(1));
        *self.active_part_index = Some(part_idx);
        part_idx
    }

    /// Removes the voice part at `part_idx` and keeps `active_part_index` valid.
    pub fn delete_voice_part(&mut self, part_idx: usize) -> bool {
        if part_idx >= self.parts.len() {
            return false;
        }
        self.parts.remove(part_idx);
        *self.active_part_index = match *self.active_part_index {
            Some(active) if active == part_idx => None,
            Some(active) if active > part_idx => Some(active - 1),
            other => other,
        };
        true
    }

    /// Removes `del_idx` (when more than one track exists), remaps all part
    /// track indices, resizes meters, and keeps active indices in bounds.
    pub fn delete_track(&mut self, del_idx: usize) -> bool {
        if self.tracks.len() <= 1 || del_idx >= self.tracks.len() {
            return false;
        }
        self.tracks.remove(del_idx);
        if del_idx < self.track_meters.len() {
            self.track_meters.remove(del_idx);
        }
        self.parts.retain(|p| p.track_index != del_idx);
        *self.active_part_index = None;
        self.wave_parts.retain(|w| w.track_index != del_idx);
        for p in self.parts.iter_mut() {
            if p.track_index > del_idx {
                p.track_index -= 1;
            }
        }
        for w in self.wave_parts.iter_mut() {
            if w.track_index > del_idx {
                w.track_index -= 1;
            }
        }
        if *self.active_track_index >= self.tracks.len() {
            *self.active_track_index = self.tracks.len().saturating_sub(1);
        }
        true
    }
}

pub(super) const DAW_TRACK_PALETTE: &[[u8; 3]] = &[
    [70, 160, 225],  // Azul estúdio
    [85, 190, 115],  // Verde esmeralda
    [225, 125, 55],  // Âmbar / Laranja
    [170, 110, 215], // Púrpura / Violeta
    [230, 90, 130],  // Rosa coral
    [45, 185, 175],  // Turquesa / Ciano
    [220, 185, 65],  // Ouro / Amarelo
    [225, 60, 75],   // Vermelho / Escarlate
];

pub(super) fn track_accent_color(index: usize, theme: &ThemeConfig) -> Color32 {
    let palette = [
        theme.accent_c32(),
        Color32::from_rgb(70, 160, 225),  // Azul estúdio
        Color32::from_rgb(225, 125, 55),  // Âmbar / Laranja
        Color32::from_rgb(85, 190, 115),  // Verde sálvia
        Color32::from_rgb(170, 110, 215), // Púrpura
        Color32::from_rgb(230, 90, 130),  // Rosa coral
        Color32::from_rgb(45, 185, 175),  // Turquesa
        Color32::from_rgb(220, 185, 65),  // Ouro
    ];
    palette[index % palette.len()]
}

pub(super) fn track_color(track: &UTrack, index: usize, theme: &ThemeConfig) -> Color32 {
    if let Some([r, g, b]) = track.color_rgb {
        Color32::from_rgb(r, g, b)
    } else {
        track_accent_color(index, theme)
    }
}

pub(super) fn format_time_sec_min(ms: f64) -> String {
    let total_secs = (ms / 1000.0).max(0.0);
    if total_secs < 60.0 {
        format!("{:.1}s", total_secs)
    } else {
        let mins = (total_secs / 60.0).floor() as u32;
        let secs = total_secs % 60.0;
        format!("{:02}:{:04.1}", mins, secs)
    }
}

pub(super) enum TrackBusAutoAction {
    SetBus(Option<String>),
    RecordAutomation(f64),
    ClearAutomation,
}

pub(super) fn apply_track_bus_auto_action(track: &mut UTrack, action: TrackBusAutoAction) {
    match action {
        TrackBusAutoAction::SetBus(bus) => {
            track.bus_group = bus;
        }
        TrackBusAutoAction::RecordAutomation(playhead_ms) => {
            let t = playhead_ms.max(0.0);
            track
                .volume_automation
                .retain(|pt| (pt.time_offset_ms - t).abs() > 5.0);
            track
                .volume_automation
                .push(crate::project::model::UExpressionPoint {
                    time_offset_ms: t,
                    value: 0.0,
                });
            track
                .volume_automation
                .sort_by(|a, b| a.time_offset_ms.total_cmp(&b.time_offset_ms));
        }
        TrackBusAutoAction::ClearAutomation => {
            track.volume_automation.clear();
            track.pan_automation.clear();
        }
    }
}

pub(super) fn draw_color_palette(
    ui: &mut egui::Ui,
    current: &mut Option<[u8; 3]>,
    lang: crate::config::AppLanguage,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        for &color in DAW_TRACK_PALETTE {
            let c32 = Color32::from_rgb(color[0], color[1], color[2]);
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::click());
            ui.painter().rect_filled(rect, Rounding::same(3.0), c32);
            let is_cur = *current == Some(color);
            if is_cur {
                ui.painter().rect_stroke(
                    rect.expand(1.5),
                    Rounding::same(4.0),
                    Stroke::new(1.5_f32, Color32::WHITE),
                );
            } else if resp.hovered() {
                ui.painter().rect_stroke(
                    rect.expand(1.0),
                    Rounding::same(4.0),
                    Stroke::new(1.0_f32, Color32::from_white_alpha(200)),
                );
            }
            if resp.clicked() {
                *current = Some(color);
                changed = true;
            }
        }
    });
    if current.is_some()
        && ui
            .button(lang.tr("Restaurar cor padrão", "Reset default color"))
            .clicked()
    {
        *current = None;
        changed = true;
    }
    changed
}

pub(super) fn draw_track_mute_btn(ui: &mut egui::Ui, mute: &mut bool, theme: &ThemeConfig) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(26.0, 20.0), egui::Sense::click());
    if response.clicked() {
        *mute = !*mute;
    }
    let is_hovered = response.hovered();
    let (bg, text_color, stroke) = if *mute {
        (
            Color32::from_rgb(215, 55, 55),
            Color32::WHITE,
            Stroke::new(1.0_f32, Color32::from_rgb(245, 110, 110)),
        )
    } else if is_hovered {
        (
            theme.bg_canvas_c32().linear_multiply(1.3),
            theme.text_primary_c32(),
            Stroke::new(1.0_f32, theme.grid_line_sub_c32()),
        )
    } else {
        (
            theme.bg_canvas_c32(),
            theme.text_muted_c32(),
            Stroke::new(1.0_f32, theme.grid_line_sub_c32().gamma_multiply(0.6)),
        )
    };
    ui.painter().rect_filled(rect, Rounding::same(3.0), bg);
    ui.painter().rect_stroke(rect, Rounding::same(3.0), stroke);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "M",
        egui::FontId::proportional(11.0),
        text_color,
    );
    response.clicked()
}

pub(super) fn draw_track_solo_btn(ui: &mut egui::Ui, solo: &mut bool, theme: &ThemeConfig) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(26.0, 20.0), egui::Sense::click());
    if response.clicked() {
        *solo = !*solo;
    }
    let is_hovered = response.hovered();
    let (bg, text_color, stroke) = if *solo {
        (
            Color32::from_rgb(235, 185, 45),
            Color32::from_rgb(20, 20, 20),
            Stroke::new(1.0_f32, Color32::from_rgb(255, 220, 90)),
        )
    } else if is_hovered {
        (
            theme.bg_canvas_c32().linear_multiply(1.3),
            theme.text_primary_c32(),
            Stroke::new(1.0_f32, theme.grid_line_sub_c32()),
        )
    } else {
        (
            theme.bg_canvas_c32(),
            theme.text_muted_c32(),
            Stroke::new(1.0_f32, theme.grid_line_sub_c32().gamma_multiply(0.6)),
        )
    };
    ui.painter().rect_filled(rect, Rounding::same(3.0), bg);
    ui.painter().rect_stroke(rect, Rounding::same(3.0), stroke);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "S",
        egui::FontId::proportional(11.0),
        text_color,
    );
    response.clicked()
}

pub(super) fn draw_vu_meter_led(
    ui: &mut egui::Ui,
    level: f32,
    peak: f32,
    width: f32,
    theme: &ThemeConfig,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width.max(20.0), 10.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, Rounding::same(2.0), theme.bg_canvas_c32());
    painter.rect_stroke(
        rect,
        Rounding::same(2.0),
        Stroke::new(0.5_f32, theme.grid_line_sub_c32().gamma_multiply(0.6)),
    );

    let inner = rect.shrink(1.0);
    let level_clamp = level.clamp(0.0, 1.0);
    if level_clamp > 0.005 {
        let fill_w = inner.width() * level_clamp;
        let seg_rect = Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
        let color = if level_clamp < 0.70 {
            Color32::from_rgb(90, 195, 110)
        } else if level_clamp < 0.90 {
            Color32::from_rgb(230, 190, 50)
        } else {
            Color32::from_rgb(235, 70, 70)
        };
        painter.rect_filled(seg_rect, Rounding::same(1.5), color);
    }

    let peak_clamp = peak.clamp(0.0, 1.0);
    if peak_clamp > 0.01 {
        let peak_x =
            (inner.left() + inner.width() * peak_clamp).clamp(inner.left(), inner.right() - 1.5);
        let peak_color = if peak_clamp >= 0.95 {
            Color32::from_rgb(255, 60, 60)
        } else {
            Color32::from_rgb(240, 240, 240)
        };
        painter.line_segment(
            [
                Pos2::new(peak_x, inner.top()),
                Pos2::new(peak_x, inner.bottom()),
            ],
            Stroke::new(1.5_f32, peak_color),
        );
    }
}

#[derive(Debug)]
pub(super) struct WaveformPreview {
    pub(super) bucket_ms: f64,
    pub(super) duration_ms: f64,
    pub(super) peaks: Vec<(f32, f32)>,
}

struct CachedWaveform {
    stamp: u128,
    preview: Arc<WaveformPreview>,
    checked_at: Instant,
}

type WaveformCache = HashMap<String, CachedWaveform>;

pub(super) fn horizontal_gesture_delta(delta: Vec2, shift: bool) -> f32 {
    delta.x + if shift { delta.y } else { 0.0 }
}

pub(super) fn move_clip_by_frame_delta(position_ms: f64, delta_x: f32, px_per_ms: f32) -> f64 {
    (position_ms + (delta_x / px_per_ms.max(f32::EPSILON)) as f64).max(0.0)
}

pub(super) fn move_track_and_remap_parts(
    tracks: &mut SharedVec<UTrack>,
    parts: &mut [UVoicePart],
    wave_parts: &mut [UWavePart],
    meters: &mut Vec<ArrangementMeterState>,
    active_track_index: &mut usize,
    from: usize,
    to: usize,
) -> bool {
    if from >= tracks.len() || to >= tracks.len() || from == to {
        return false;
    }

    let track = tracks.remove(from);
    tracks.insert(to, track);
    if from < meters.len() {
        let meter = meters.remove(from);
        meters.insert(to.min(meters.len()), meter);
    }
    for part in parts {
        part.track_index = remap_track_index(part.track_index, from, to);
    }
    for wave in wave_parts {
        wave.track_index = remap_track_index(wave.track_index, from, to);
    }
    *active_track_index = remap_track_index(*active_track_index, from, to);
    true
}

pub(super) fn remap_track_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        return to;
    }
    if from < to && (from..=to).contains(&index) {
        return index.saturating_sub(1);
    }
    if to < from && (to..=from).contains(&index) {
        return index.saturating_add(1);
    }
    index
}

pub(super) fn audio_part_level(wave: &UWavePart, track: &UTrack, playhead_ms: f64) -> Option<f32> {
    let duration = wave.duration_ms.max(0.0);
    if duration <= 0.0
        || playhead_ms < wave.position_ms
        || playhead_ms >= wave.position_ms + duration
    {
        return None;
    }
    let preview = cached_waveform(&wave.file_path)?;
    let source_ms =
        (wave.file_offset_ms + playhead_ms - wave.position_ms).clamp(0.0, preview.duration_ms);
    let bucket = (source_ms / preview.bucket_ms).floor() as usize;
    let (low, high) = *preview
        .peaks
        .get(bucket.min(preview.peaks.len().saturating_sub(1)))?;
    let linear_gain =
        10.0f32.powf(((wave.volume_db + track.volume_db_at_ms(playhead_ms)) as f32) / 20.0);
    Some((low.abs().max(high.abs()) * linear_gain).clamp(0.0, 1.0))
}

pub(super) fn draw_track_bus_and_automation_controls(
    ui: &mut egui::Ui,
    track: &UTrack,
    track_index: usize,
    playhead_ms: f64,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
) -> Option<TrackBusAutoAction> {
    let mut action = None;
    let current_bus = track.bus_group.as_deref().unwrap_or("Master").to_string();
    let auto_count = track.volume_automation.len() + track.pan_automation.len();
    let has_routing_or_auto = track.bus_group.is_some() || auto_count > 0;
    let menu_label = if has_routing_or_auto { "⋯•" } else { "⋯" };
    let menu_color = if has_routing_or_auto {
        theme.accent_c32()
    } else {
        theme.text_muted_c32()
    };

    ui.menu_button(
        egui::RichText::new(menu_label).size(9.5).color(menu_color),
        |ui| {
            ui.set_min_width(180.0);
            ui.label(
                egui::RichText::new(format!(
                    "{} ({current_bus})",
                    lang.tr("Subgrupo / Bus", "Subgroup / Bus")
                ))
                .strong()
                .size(10.0),
            );
            for (value, label) in [
                (None, "Master"),
                (Some("Lead"), "Lead"),
                (Some("Harmony"), "Harmony"),
                (Some("Backing"), "Backing"),
                (Some("Inst"), "Inst"),
            ] {
                if ui
                    .selectable_label(track.bus_group.as_deref() == value, label)
                    .clicked()
                {
                    action = Some(TrackBusAutoAction::SetBus(value.map(String::from)));
                    ui.close_menu();
                }
            }
            ui.separator();
            ui.label(
                egui::RichText::new(format!(
                    "{} ({auto_count} pts)",
                    lang.tr("Automação", "Automation")
                ))
                .strong()
                .size(10.0),
            );
            if ui
                .button(lang.tr(
                    "Gravar ponto de Volume/Pan na agulha",
                    "Record Volume/Pan point at playhead",
                ))
                .clicked()
            {
                action = Some(TrackBusAutoAction::RecordAutomation(playhead_ms));
                ui.close_menu();
            }
            if auto_count > 0
                && ui
                    .button(lang.tr("Limpar automação da faixa", "Clear track automation"))
                    .clicked()
            {
                action = Some(TrackBusAutoAction::ClearAutomation);
                ui.close_menu();
            }
            let _ = track_index;
        },
    )
    .response
    .on_hover_text(format!(
        "Bus: {current_bus} · {}: {auto_count} pts",
        lang.tr("Automação", "Automation")
    ));
    action
}

pub(super) fn cached_waveform(path: &str) -> Option<Arc<WaveformPreview>> {
    static CACHE: OnceLock<Mutex<WaveformCache>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let now = Instant::now();

    // A waveform is painted every frame. Avoid a filesystem metadata request
    // for every audio part at 60 FPS; checking once per second still refreshes
    // an externally replaced file promptly without stalling the UI.
    if let Ok(cache) = cache.lock() {
        if let Some(cached) = cache.get(path) {
            if now.duration_since(cached.checked_at) < Duration::from_secs(1) {
                return Some(Arc::clone(&cached.preview));
            }
        }
    }

    let stamp = std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();

    if let Ok(mut cache) = cache.lock() {
        if let Some(cached) = cache.get_mut(path) {
            cached.checked_at = now;
            if cached.stamp == stamp {
                return Some(Arc::clone(&cached.preview));
            }
        }
    }

    let audio = crate::audio::load_audio_file(path).ok()?;
    let channels = usize::from(audio.channels.max(1));
    let frames = audio.samples.len() / channels;
    if frames == 0 {
        return None;
    }
    // Store one signed peak envelope per millisecond. The painter aggregates
    // these buckets to the current pixel width, preserving transients when
    // zoomed in and preventing aliased bars when zoomed out.
    let bucket_ms = 1.0f64;
    let frames_per_bucket = ((audio.sample_rate as f64 * bucket_ms) / 1000.0)
        .round()
        .max(1.0) as usize;
    let bucket_count = frames.div_ceil(frames_per_bucket).max(1);
    let mut peaks = Vec::with_capacity(bucket_count);
    for bucket in 0..bucket_count {
        let start = bucket * frames_per_bucket;
        let end = (start + frames_per_bucket).min(frames);
        let (mut min, mut max) = (1.0f32, -1.0f32);
        for frame in start..end {
            let sample = (0..channels)
                .map(|channel| audio.samples[frame * channels + channel])
                .sum::<f32>()
                / channels as f32;
            min = min.min(sample);
            max = max.max(sample);
        }
        peaks.push((min, max));
    }
    if let Ok(mut guard) = cache.lock() {
        let preview = Arc::new(WaveformPreview {
            bucket_ms,
            duration_ms: audio.duration_ms,
            peaks,
        });
        guard.insert(
            path.to_owned(),
            CachedWaveform {
                stamp,
                preview: Arc::clone(&preview),
                checked_at: now,
            },
        );
        return Some(preview);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{
        horizontal_gesture_delta, move_clip_by_frame_delta, move_track_and_remap_parts,
        remap_track_index,
    };
    use crate::gui::piano_roll::state::ArrangementMeterState;
    use crate::project::model::{UTrack, UVoicePart, UWavePart};
    use crate::project::SharedVec;
    use eframe::egui::Vec2;

    #[test]
    fn clip_drag_applies_only_the_current_frame_delta() {
        let mut position = 1_000.0;
        for _ in 0..10 {
            position = move_clip_by_frame_delta(position, 10.0, 0.1);
        }
        assert_eq!(position, 2_000.0);
    }

    #[test]
    fn arrangement_maps_trackpad_and_shift_wheel_to_horizontal_axis() {
        assert_eq!(horizontal_gesture_delta(Vec2::new(12.0, 40.0), false), 12.0);
        assert_eq!(horizontal_gesture_delta(Vec2::new(12.0, 40.0), true), 52.0);
    }

    #[test]
    fn moving_a_track_remaps_all_part_indices_and_selection() {
        let mut tracks = SharedVec::from(vec![
            UTrack {
                name: "A".into(),
                ..UTrack::default()
            },
            UTrack {
                name: "B".into(),
                ..UTrack::default()
            },
            UTrack {
                name: "C".into(),
                ..UTrack::default()
            },
        ]);
        let mut parts = vec![UVoicePart::new("part-a", 0), UVoicePart::new("part-c", 2)];
        let mut waves = vec![UWavePart {
            name: "audio-b".into(),
            file_path: String::new(),
            track_index: 1,
            position_ms: 0.0,
            file_offset_ms: 0.0,
            volume_db: 0.0,
            duration_ms: 100.0,
        }];
        let mut meters = vec![
            ArrangementMeterState {
                level: 0.1,
                peak: 0.2,
            },
            ArrangementMeterState {
                level: 0.3,
                peak: 0.4,
            },
            ArrangementMeterState {
                level: 0.5,
                peak: 0.6,
            },
        ];
        let mut active = 0;

        assert!(move_track_and_remap_parts(
            &mut tracks,
            &mut parts,
            &mut waves,
            &mut meters,
            &mut active,
            0,
            2,
        ));
        assert_eq!(
            tracks
                .iter()
                .map(|track| track.name.as_str())
                .collect::<Vec<_>>(),
            ["B", "C", "A"]
        );
        assert_eq!(
            parts
                .iter()
                .map(|part| part.track_index)
                .collect::<Vec<_>>(),
            [2, 1]
        );
        assert_eq!(waves[0].track_index, 0);
        assert_eq!(
            meters.iter().map(|meter| meter.level).collect::<Vec<_>>(),
            [0.3, 0.5, 0.1]
        );
        assert_eq!(active, 2);
    }

    #[test]
    fn remap_track_index_preserves_unrelated_tracks() {
        assert_eq!(remap_track_index(4, 1, 3), 4);
        assert_eq!(remap_track_index(2, 1, 3), 1);
        assert_eq!(remap_track_index(2, 3, 1), 3);
    }

    #[test]
    fn arrangement_context_aligns_track_part_creation_deletion_and_i18n() {
        use super::ArrangementContext;
        use crate::config::AppLanguage;
        use crate::gui::theme::ThemeConfig;

        for (lang, expected_part_prefix, expected_singer) in [
            (AppLanguage::PtBr, "Parte", "Cantor Padrão"),
            (AppLanguage::EnUs, "Part", "Default Singer"),
        ] {
            let theme = ThemeConfig::default();
            let mut tracks = SharedVec::from(vec![UTrack::default()]);
            let mut parts = SharedVec::from(vec![UVoicePart::new("Initial", 0)]);
            let mut waves = SharedVec::new();
            let mut active_track = 0usize;
            let mut active_part = Some(0usize);
            let mut playhead = 1_200.0;
            let mut zoom = 0.05f32;
            let mut scroll_x = 0.0f32;
            let mut scroll_y = 0.0f32;
            let mut follow_override = false;
            let mut drag_track = None;
            let mut meters = vec![ArrangementMeterState::default()];
            let mut fx = crate::gui::fx_rack_dialog::FxRackDialogState::default();
            let mut master = crate::audio::FxRackConfig::default();
            let mut singer_to_activate = None;

            let mut ctx = ArrangementContext {
                theme: &theme,
                tracks: &mut tracks,
                parts: &mut parts,
                wave_parts: &mut waves,
                active_track_index: &mut active_track,
                active_part_index: &mut active_part,
                playhead_ms: &mut playhead,
                px_per_ms: &mut zoom,
                bpm: 120.0,
                horizontal_scroll_offset: &mut scroll_x,
                vertical_scroll_offset: &mut scroll_y,
                horizontal_follow_user_override: &mut follow_override,
                drag_track: &mut drag_track,
                track_meters: &mut meters,
                is_playing: false,
                fx_rack_dialog_state: &mut fx,
                lang,
                master_fx: &mut master,
                available_singers: &[],
                singer_to_activate: &mut singer_to_activate,
            };

            let new_track = ctx.add_vocal_track();
            assert_eq!(new_track, 1);
            assert_eq!(*ctx.active_track_index, 1);
            assert_eq!(*ctx.active_part_index, Some(1));
            assert_eq!(ctx.track_meters.len(), 2);
            assert_eq!(ctx.tracks[1].singer, expected_singer);
            assert_eq!(ctx.parts[1].name, format!("{expected_part_prefix} 2"));
            assert_eq!(ctx.parts[1].position_ms, 0.0);

            let extra_part = ctx.add_voice_part(1, -250.0, 2_000.0);
            assert_eq!(extra_part, 2);
            assert_eq!(ctx.parts[2].position_ms, 0.0);
            assert_eq!(ctx.parts[2].duration_ms, 2_000.0);
            assert_eq!(*ctx.active_part_index, Some(2));

            // Deleting an earlier part shifts active_part_index down by 1.
            assert!(ctx.delete_voice_part(0));
            assert_eq!(*ctx.active_part_index, Some(1));
            // Deleting the active part clears active_part_index.
            assert!(ctx.delete_voice_part(1));
            assert_eq!(*ctx.active_part_index, None);

            // Deleting a track succeeds when >1 track exists and remaps indices.
            assert!(ctx.delete_track(0));
            assert_eq!(ctx.tracks.len(), 1);
            assert_eq!(ctx.parts[0].track_index, 0);
            // Cannot delete the last remaining track.
            assert!(!ctx.delete_track(0));
        }
    }

    #[test]
    fn idle_horizontal_and_vertical_arrangement_frames_preserve_shared_vec_arcs() {
        use super::{horizontal, vertical, ArrangementContext};
        use crate::config::AppLanguage;
        use crate::gui::theme::ThemeConfig;
        use crate::project::model::UNote;
        use eframe::egui::{self, Pos2, Rect};

        let theme = ThemeConfig::default();
        let mut tracks = SharedVec::from(vec![UTrack::default(), UTrack::default()]);
        let mut part = UVoicePart::new("Vocal", 0);
        part.notes.push(UNote::new("ka", "C4", 100.0, 480.0));
        let mut parts = SharedVec::from(vec![part]);
        let mut waves = SharedVec::from(vec![UWavePart {
            name: "Inst".into(),
            file_path: String::new(),
            track_index: 1,
            position_ms: 0.0,
            file_offset_ms: 0.0,
            volume_db: 0.0,
            duration_ms: 2_000.0,
        }]);

        let tracks_snap = tracks.clone();
        let parts_snap = parts.clone();
        let notes_snap = parts[0].notes.clone();
        let waves_snap = waves.clone();

        let mut active_track = 0usize;
        let mut active_part = Some(0usize);
        let mut playhead = 0.0;
        let mut zoom = 0.05f32;
        let mut scroll_x = 0.0f32;
        let mut scroll_y = 0.0f32;
        let mut follow_override = false;
        let mut drag_track = None;
        let mut meters = vec![ArrangementMeterState::default(); 2];
        let mut fx = crate::gui::fx_rack_dialog::FxRackDialogState::default();
        let mut master = crate::audio::FxRackConfig::default();
        let mut singer_to_activate = None;

        for draw_vertical in [false, true] {
            let egui_ctx = egui::Context::default();
            let _ = egui_ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 500.0))),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let mut arr_ctx = ArrangementContext {
                            theme: &theme,
                            tracks: &mut tracks,
                            parts: &mut parts,
                            wave_parts: &mut waves,
                            active_track_index: &mut active_track,
                            active_part_index: &mut active_part,
                            playhead_ms: &mut playhead,
                            px_per_ms: &mut zoom,
                            bpm: 120.0,
                            horizontal_scroll_offset: &mut scroll_x,
                            vertical_scroll_offset: &mut scroll_y,
                            horizontal_follow_user_override: &mut follow_override,
                            drag_track: &mut drag_track,
                            track_meters: &mut meters,
                            is_playing: false,
                            fx_rack_dialog_state: &mut fx,
                            lang: AppLanguage::EnUs,
                            master_fx: &mut master,
                            available_singers: &[],
                            singer_to_activate: &mut singer_to_activate,
                        };
                        let changed = if draw_vertical {
                            vertical::draw_arrangement_view(ui, &mut arr_ctx)
                        } else {
                            horizontal::draw_arrangement_view(ui, &mut arr_ctx)
                        };
                        assert!(!changed);
                    });
                },
            );
            assert!(
                tracks.ptr_eq(&tracks_snap),
                "idle frame (vertical={draw_vertical}) must not fork tracks SharedVec"
            );
            assert!(
                parts.ptr_eq(&parts_snap),
                "idle frame (vertical={draw_vertical}) must not fork parts SharedVec"
            );
            assert!(
                parts[0].notes.ptr_eq(&notes_snap),
                "idle frame (vertical={draw_vertical}) must not fork notes SharedVec"
            );
            assert!(
                waves.ptr_eq(&waves_snap),
                "idle frame (vertical={draw_vertical}) must not fork wave_parts SharedVec"
            );
        }
    }
}
