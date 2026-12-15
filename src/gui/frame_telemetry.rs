use std::collections::VecDeque;

const MAX_SAMPLES_PER_BUCKET: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePhase {
    UiIdle,
    Playback,
    BackgroundRender,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PercentileStats {
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub sample_count: usize,
}

#[derive(Debug, Clone, Default)]
pub struct FrameTelemetryCollector {
    ui_idle: VecDeque<f32>,
    playback: VecDeque<f32>,
    background_render: VecDeque<f32>,
}

impl FrameTelemetryCollector {
    pub fn record(&mut self, frame_ms: f32, is_playing: bool, is_rendering: bool) {
        if !frame_ms.is_finite() || frame_ms <= 0.0 || frame_ms > 1_000.0 {
            return;
        }
        let phase = if is_rendering {
            FramePhase::BackgroundRender
        } else if is_playing {
            FramePhase::Playback
        } else {
            FramePhase::UiIdle
        };
        self.record_phase(phase, frame_ms);
    }

    pub fn record_phase(&mut self, phase: FramePhase, frame_ms: f32) {
        if !frame_ms.is_finite() || frame_ms <= 0.0 || frame_ms > 1_000.0 {
            return;
        }
        let bucket = match phase {
            FramePhase::UiIdle => &mut self.ui_idle,
            FramePhase::Playback => &mut self.playback,
            FramePhase::BackgroundRender => &mut self.background_render,
        };
        if bucket.len() >= MAX_SAMPLES_PER_BUCKET {
            bucket.pop_front();
        }
        bucket.push_back(frame_ms);
    }

    pub fn stats(&self, phase: FramePhase) -> PercentileStats {
        let bucket = match phase {
            FramePhase::UiIdle => &self.ui_idle,
            FramePhase::Playback => &self.playback,
            FramePhase::BackgroundRender => &self.background_render,
        };
        compute_percentiles(bucket)
    }

    pub fn summary_line(&self) -> String {
        let ui = self.stats(FramePhase::UiIdle);
        let play = self.stats(FramePhase::Playback);
        let render = self.stats(FramePhase::BackgroundRender);
        format!(
            "Frame-Time (ms) · UI P50/P95/P99: {:.1}/{:.1}/{:.1} · Playback: {:.1}/{:.1}/{:.1} · Render: {:.1}/{:.1}/{:.1}",
            ui.p50_ms,
            ui.p95_ms,
            ui.p99_ms,
            play.p50_ms,
            play.p95_ms,
            play.p99_ms,
            render.p50_ms,
            render.p95_ms,
            render.p99_ms,
        )
    }
}

fn compute_percentiles(samples: &VecDeque<f32>) -> PercentileStats {
    if samples.is_empty() {
        return PercentileStats::default();
    }
    let mut sorted: Vec<f32> = samples.iter().copied().collect();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let len = sorted.len();
    let idx = |q: f32| -> usize {
        (((len.saturating_sub(1)) as f32) * q.clamp(0.0, 1.0)).round() as usize
    };
    PercentileStats {
        p50_ms: sorted[idx(0.50)],
        p95_ms: sorted[idx(0.95)],
        p99_ms: sorted[idx(0.99)],
        sample_count: len,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_telemetry_separates_phases_and_computes_percentiles() {
        let mut collector = FrameTelemetryCollector::default();
        for i in 1..=100 {
            collector.record(i as f32 * 0.2, false, false);
        }
        for i in 1..=20 {
            collector.record(10.0 + i as f32 * 0.5, true, false);
        }
        for i in 1..=10 {
            collector.record(15.0 + i as f32, false, true);
        }

        let ui = collector.stats(FramePhase::UiIdle);
        assert_eq!(ui.sample_count, 100);
        assert!((ui.p50_ms - 10.0).abs() <= 0.3);
        assert!((ui.p95_ms - 19.0).abs() <= 0.3);
        assert!((ui.p99_ms - 19.8).abs() <= 0.3);

        let play = collector.stats(FramePhase::Playback);
        assert_eq!(play.sample_count, 20);
        assert!(play.p95_ms > ui.p50_ms);

        let render = collector.stats(FramePhase::BackgroundRender);
        assert_eq!(render.sample_count, 10);
        assert!(render.p99_ms >= 24.0);

        let summary = collector.summary_line();
        assert!(summary.contains("UI P50/P95/P99"));
        assert!(summary.contains("Playback:"));
        assert!(summary.contains("Render:"));
    }
}
