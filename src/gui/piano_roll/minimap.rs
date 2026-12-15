use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TimelinePlaybackStatus<'a> {
    pub is_rendering: bool,
    pub is_playing: bool,
    pub render_progress: f32,
    pub render_event: Option<crate::renderer::RenderProgressEvent>,
    pub elapsed_seconds: f64,
    pub is_exporting: bool,
    pub language: crate::config::AppLanguage,
    pub title: &'a str,
    pub message: &'a str,
    pub engine: &'a str,
    pub total_duration_ms: f64,
    pub has_error: bool,
}

impl Default for TimelinePlaybackStatus<'static> {
    fn default() -> Self {
        Self {
            is_rendering: false,
            is_playing: false,
            render_progress: 1.0,
            render_event: None,
            elapsed_seconds: 0.0,
            is_exporting: false,
            language: crate::config::AppLanguage::default(),
            title: "Pronto",
            message: "Pronto",
            engine: "",
            total_duration_ms: 0.0,
            has_error: false,
        }
    }
}

pub(super) fn draw(
    ui: &mut egui::Ui,
    notes: &[UNote],
    state: &mut PianoRollState,
    theme: &ThemeConfig,
    keyboard_width: f32,
    timeline_scroll_x: f32,
    total_canvas_ms: f64,
    _playback: TimelinePlaybackStatus<'_>,
    on_playhead_scrubbed: &mut dyn FnMut(f64),
) {
    // Timeline Mini-Map (Radar)
    if state.show_minimap {
        let (minimap_rect, minimap_resp) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), state.minimap_height),
            Sense::click_and_drag(),
        );
        let m_painter = ui.painter_at(minimap_rect);
        m_painter.rect_filled(
            minimap_rect,
            theme.ui_rounding(),
            theme.c32_alpha(theme.bg_canvas, 0.94),
        );
        m_painter.line_segment(
            [
                Pos2::new(minimap_rect.min.x, minimap_rect.max.y),
                Pos2::new(minimap_rect.max.x, minimap_rect.max.y),
            ],
            Stroke::new(1.0_f32, theme.grid_line_bar_c32().linear_multiply(0.72)),
        );

        // Subtle icon instead of loud "RADAR" text
        m_painter.text(
            Pos2::new(minimap_rect.min.x + 8.0, minimap_rect.center().y),
            egui::Align2::LEFT_CENTER,
            "▬▬",
            egui::FontId::monospace(8.0),
            theme.text_muted_c32().linear_multiply(0.65),
        );

        let map_span_x = (minimap_rect.width() - keyboard_width).max(10.0);
        let map_origin_x = minimap_rect.min.x + keyboard_width;

        // Draw miniature notes in radar
        for n in notes.iter() {
            let n_x_norm = (n.position_ms / total_canvas_ms).clamp(0.0, 1.0) as f32;
            let n_w_norm = ((n.duration_ms / total_canvas_ms).clamp(0.001, 1.0)) as f32;
            let nx = map_origin_x + n_x_norm * map_span_x;
            let nw = (n_w_norm * map_span_x).max(2.0);

            let k_norm = (state.max_midi.saturating_sub(n.midi_key()) as f32
                / (state.max_midi - state.min_midi).max(1) as f32)
                .clamp(0.0, 1.0);
            let ny = minimap_rect.min.y + 2.0 + k_norm * (state.minimap_height - 6.0);

            m_painter.rect_filled(
                Rect::from_min_size(Pos2::new(nx, ny), Vec2::new(nw, 2.0)),
                Rounding::same(0.5),
                theme.c32_alpha(theme.note_fill, 0.75),
            );
        }

        // Viewport window overlay
        let visible_w = (ui.available_width() - keyboard_width).max(10.0);
        // Keep the state in the same range as the ScrollArea. Without this,
        // dragging against the physical window edge can repeatedly alternate
        // between the radar's unconstrained target and ScrollArea's clamped
        // value, producing a visible shake.
        let max_scroll_x = (total_canvas_ms * state.px_per_ms as f64) as f32 - visible_w;
        let max_scroll_x = max_scroll_x.max(0.0);
        let vp_start_norm =
            ((timeline_scroll_x / state.px_per_ms) as f64 / total_canvas_ms).clamp(0.0, 1.0) as f32;
        let vp_dur_ms = (visible_w / state.px_per_ms) as f64;
        let vp_w_norm = ((vp_dur_ms / total_canvas_ms).clamp(0.01, 1.0)) as f32;

        let vp_rect = Rect::from_min_max(
            Pos2::new(
                map_origin_x + vp_start_norm * map_span_x,
                minimap_rect.min.y + 1.0,
            ),
            Pos2::new(
                map_origin_x + (vp_start_norm + vp_w_norm) * map_span_x,
                minimap_rect.max.y - 1.0,
            ),
        );
        let is_vp_hovered = minimap_resp
            .hover_pos()
            .map_or(false, |pos| vp_rect.contains(pos));

        if is_vp_hovered {
            if minimap_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
        }

        let vp_fill = if is_vp_hovered || minimap_resp.dragged() {
            theme.c32_alpha(theme.accent_color, 0.35)
        } else {
            theme.focus_glow_c32()
        };
        let vp_stroke = if is_vp_hovered || minimap_resp.dragged() {
            Stroke::new(1.8_f32, theme.accent_c32())
        } else {
            Stroke::new(1.0_f32, theme.accent_c32())
        };

        m_painter.rect_filled(vp_rect, theme.ui_rounding(), vp_fill);
        m_painter.rect_stroke(vp_rect, theme.ui_rounding(), vp_stroke);

        // Playhead in minimap: a strong line, a small tracker head, and a
        // restrained halo make the shared transport clock easy to follow.
        let playhead_norm = (state.playhead_ms / total_canvas_ms).clamp(0.0, 1.0) as f32;
        let playhead_map_x = map_origin_x + playhead_norm * map_span_x;
        if state.is_playing {
            ui.ctx().request_repaint();
        }
        m_painter.line_segment(
            [
                Pos2::new(playhead_map_x, minimap_rect.min.y),
                Pos2::new(playhead_map_x, minimap_rect.max.y),
            ],
            Stroke::new(1.4_f32, theme.playhead_c32()),
        );
        m_painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(playhead_map_x - 4.0, minimap_rect.min.y),
                Pos2::new(playhead_map_x + 4.0, minimap_rect.min.y),
                Pos2::new(playhead_map_x, minimap_rect.min.y + 6.0),
            ],
            theme.playhead_c32(),
            Stroke::NONE,
        ));

        // A drag that starts inside the viewport keeps the existing viewport
        // navigation. A simple click anywhere on the timeline scrubs the
        // shared playhead instead.
        if minimap_resp.drag_started() {
            state.minimap_drag_scroll_origin = Some(state.horizontal_scroll_offset);
            state.minimap_drag_pointer_origin = ui.input(|i| i.pointer.press_origin().map(|p| p.x));
            state.minimap_navigation_active = true;
            state.horizontal_follow_user_override = true;
        }
        if minimap_resp.dragged() && state.minimap_drag_scroll_origin.is_some() {
            state.minimap_navigation_active = true;
            state.horizontal_follow_user_override = true;
            // egui drag_delta is per-frame. Anchor both coordinates at press
            // so repeated moves and stationary held frames keep the viewport.
            let origin = state
                .minimap_drag_scroll_origin
                .unwrap_or(timeline_scroll_x);
            let pointer_delta = ui.input(|i| {
                i.pointer
                    .interact_pos()
                    .zip(state.minimap_drag_pointer_origin)
                    .map_or(0.0, |(p, start)| p.x - start)
            });
            let delta_ms = (pointer_delta / map_span_x) as f64 * total_canvas_ms;
            state.horizontal_scroll_offset =
                (origin + (delta_ms * state.px_per_ms as f64) as f32).clamp(0.0, max_scroll_x);
            ui.ctx().request_repaint();
        } else if minimap_resp.clicked() {
            state.minimap_navigation_active = true;
            state.horizontal_follow_user_override = true;
            if let Some(mpos) = minimap_resp.interact_pointer_pos() {
                if mpos.x >= map_origin_x && mpos.x <= map_origin_x + map_span_x {
                    let click_norm = ((mpos.x - map_origin_x) / map_span_x).clamp(0.0, 1.0) as f64;
                    let scrubbed_t = click_norm * total_canvas_ms;
                    state.playhead_ms = scrubbed_t;
                    on_playhead_scrubbed(scrubbed_t);
                }
            }
        } else if !ui.input(|input| input.pointer.primary_down()) {
            // The release may happen outside the radar. Use the global button
            // state so a completed drag always drops its saved origin.
            state.minimap_drag_scroll_origin = None;
            state.minimap_drag_pointer_origin = None;
        }
    }
}

/// Summarizes `(badge_label, detail_text, progress_fraction, is_error)` for the
/// global VS Code-style footer status bar.
pub(crate) fn summarize_playback_status(
    playback: TimelinePlaybackStatus<'_>,
    playhead_ms: f64,
) -> (&'static str, String, Option<f32>, bool) {
    let event = playback.render_event;
    let stage = event.map(|event| event.stage);
    let is_error = playback.has_error || stage == Some(crate::renderer::RenderStage::Failed);
    let (label, stage_detail) = if is_error {
        (playback.language.tr("ERRO", "ERROR"), playback.message)
    } else if stage == Some(crate::renderer::RenderStage::Cancelled) {
        (
            playback.language.tr("CANCELADO", "CANCELLED"),
            playback.message,
        )
    } else if stage == Some(crate::renderer::RenderStage::Complete) {
        (
            playback.language.tr("CONCLUÍDO", "COMPLETE"),
            playback.message,
        )
    } else if playback.is_rendering {
        let label = if playback.is_exporting {
            playback.language.tr("EXPORTANDO", "EXPORTING")
        } else {
            playback.language.tr("PRÉVIA", "PREVIEW")
        };
        let detail = match stage {
            Some(crate::renderer::RenderStage::Rendering) => {
                playback.language.tr("Sintetizando", "Synthesizing")
            }
            Some(crate::renderer::RenderStage::Mixing) => {
                playback.language.tr("Mixando faixas", "Mixing tracks")
            }
            Some(crate::renderer::RenderStage::Finalizing) => {
                playback.language.tr("Finalizando", "Finalizing")
            }
            _ => playback.language.tr("Preparando áudio", "Preparing audio"),
        };
        (label, detail)
    } else {
        (
            playback.language.tr("PRONTO", "READY"),
            playback.language.tr("Renderização pronta", "Render ready"),
        )
    };

    let progress = if playback.is_playing {
        Some(if playback.total_duration_ms > 0.0 {
            (playhead_ms / playback.total_duration_ms).clamp(0.0, 1.0) as f32
        } else {
            0.0
        })
    } else if playback.is_rendering {
        event
            .and_then(|event| event.fraction)
            .or_else(|| (stage == Some(crate::renderer::RenderStage::Complete)).then_some(1.0))
    } else {
        None
    };

    let count_detail = event
        .and_then(|event| event.completed.zip(event.total))
        .map(|(completed, total)| format!("{completed}/{total}"));
    let detail = if playback.is_playing && !playback.is_rendering {
        playback.message.to_string()
    } else if let Some(count) = count_detail {
        format!(
            "{stage_detail} · {count} {}",
            playback.language.tr("faixas", "tracks")
        )
    } else {
        stage_detail.to_string()
    };

    (label, detail, progress, is_error)
}
