use crate::gui::KamafeuStudioApp;
use eframe::egui;
use std::sync::OnceLock;
use web_time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AppliedStyleKey {
    touch_first: bool,
    animation_time_bits: u32,
}

impl AppliedStyleKey {
    pub(crate) fn new(touch_first: bool, animation_time: f32) -> Self {
        Self {
            touch_first,
            animation_time_bits: animation_time.to_bits(),
        }
    }
}

fn parse_ui_input_log_flag(value: Option<&str>) -> bool {
    value.is_some_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "on" | "yes"
        )
    })
}

fn ui_input_logging_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    let flag = *ENABLED.get_or_init(|| {
        parse_ui_input_log_flag(std::env::var("KAMAFEU_LOG_UI_INPUT").ok().as_deref())
    });
    flag && crate::terminal_log::is_verbose()
}

fn apply_frame_style(ctx: &egui::Context, touch_first: bool, animation_time: f32) {
    ctx.style_mut(|style| {
        // Give hover/focus states a short, quiet interpolation instead of
        // switching abruptly between high-contrast surfaces.
        style.animation_time = animation_time;
        if touch_first {
            style.spacing.item_spacing = egui::vec2(7.0, 6.0);
            style.spacing.button_padding = egui::vec2(10.0, 7.0);
            style.spacing.interact_size = egui::vec2(44.0, 44.0);
            style.spacing.menu_margin = egui::Margin::same(7.0);
        } else {
            style.spacing.item_spacing = egui::vec2(6.0, 4.0);
            style.spacing.button_padding = egui::vec2(7.0, 4.0);
            style.spacing.interact_size = egui::vec2(24.0, 24.0);
            style.spacing.menu_margin = egui::Margin::same(3.0);
        }

        // Escala tipográfica deliberada: o editor pode ser denso, mas
        // seus níveis de informação precisam ser imediatamente distintos.
        let body_size = 13.0;
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(body_size));
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::proportional(if touch_first { 13.0 } else { 12.0 }),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::proportional(if touch_first { 11.5 } else { 11.0 }),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::proportional(if touch_first { 17.0 } else { 16.0 }),
        );
    });
}

impl eframe::App for KamafeuStudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ui_input_logging_enabled() {
            let (primary_pressed, secondary_pressed, middle_pressed, pointer_pos, modifiers) = ctx
                .input(|input| {
                    (
                        input.pointer.primary_pressed(),
                        input.pointer.secondary_pressed(),
                        input.pointer.button_pressed(egui::PointerButton::Middle),
                        input.pointer.latest_pos(),
                        input.modifiers,
                    )
                });
            if primary_pressed || secondary_pressed || middle_pressed {
                crate::terminal_log::debug(
                    "UI",
                    format!(
                        "pointer={} position={:?} modifiers=shift:{} ctrl:{} alt:{} command:{}",
                        if primary_pressed {
                            "primary"
                        } else if secondary_pressed {
                            "secondary"
                        } else {
                            "middle"
                        },
                        pointer_pos,
                        modifiers.shift,
                        modifiers.ctrl,
                        modifiers.alt,
                        modifiers.command,
                    ),
                );
            }

            let key_events: Vec<String> = ctx.input(|input| {
                input
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        egui::Event::Key {
                            key,
                            physical_key,
                            pressed,
                            repeat,
                            modifiers,
                        } => Some(format!(
                            "key={key:?} physical={physical_key:?} pressed={pressed} repeat={repeat} modifiers=shift:{} ctrl:{} alt:{} command:{}",
                            modifiers.shift,
                            modifiers.ctrl,
                            modifiers.alt,
                            modifiers.command,
                        )),
                        egui::Event::Text(text) => Some(format!("text={text:?}")),
                        _ => None,
                    })
                    .collect()
            });
            for event in key_events {
                crate::terminal_log::debug("UI", format!("keyboard {event}"));
            }
        }

        if ctx.input(|input| input.viewport().close_requested()) {
            if self.is_dirty && self.config.workflow.confirm_on_exit_dirty {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.exit_confirmation_open = true;
            } else {
                self.audio_player.stop();
                self.audio_player.stop_note_preview();
            }
        }
        // Some macOS window managers ignore `ViewportBuilder::with_maximized`
        // during native window creation. Apply it once after the first frame,
        // when the viewport already exists, without overriding later toggles.
        #[cfg(not(target_arch = "wasm32"))]
        if self.startup_maximize_requested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            self.startup_maximize_requested = false;
        }

        let now = Instant::now();
        let frame_ms = now.duration_since(self.last_frame_instant).as_secs_f32() * 1_000.0;
        self.last_frame_instant = now;
        let is_bg_rendering =
            self.render_rx.is_some() || self.export_in_progress || self.render_progress < 1.0;
        self.frame_telemetry
            .record(frame_ms, self.piano_roll_state.is_playing, is_bg_rendering);
        if self.piano_roll_state.is_playing
            && !self.piano_roll_state.animation_quality_reduced
            && frame_ms.is_finite()
            && frame_ms < 50.0
        {
            self.frame_time_ema_ms = self.frame_time_ema_ms * 0.9 + frame_ms * 0.1;
        } else {
            self.frame_time_ema_ms = self.frame_time_ema_ms * 0.85 + 16.0 * 0.15;
        }
        let animation_policy = self.animation_policy();
        self.piano_roll_state.animation_quality_reduced = matches!(
            animation_policy.quality(),
            crate::gui::animation::AnimationQuality::Reduced
        );
        let active_scale = self.config.ui_scale_factor.clamp(0.7, 2.0);
        if (ctx.zoom_factor() - active_scale).abs() > 0.001 {
            ctx.set_zoom_factor(active_scale);
        }

        // Desktop remains compact at every window size. Touch-sized spacing is
        // reserved for Android and narrow browser layouts.
        let touch_first = super::touch_first_layout(ctx);
        let animation_time = if animation_policy.enabled && !animation_policy.reduce_motion {
            let base = if animation_policy.allows_motion() {
                0.16
            } else {
                0.08
            };
            base / animation_policy.normalized_speed()
        } else {
            0.0
        };
        let style_key = AppliedStyleKey::new(touch_first, animation_time);
        if self.last_applied_style != Some(style_key) {
            apply_frame_style(ctx, touch_first, animation_time);
            self.last_applied_style = Some(style_key);
        }

        let project_name = if let Some(ref path) = self.current_project_path {
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("project.aps")
                .to_string()
        } else {
            let stem = self.project.name.trim();
            if stem.is_empty() {
                "Novo Projeto".to_string()
            } else {
                stem.to_string()
            }
        };
        let window_title = if self.is_dirty {
            format!(
                "* {} - Kamafeu Studio v{} ({})",
                project_name,
                crate::APP_VERSION,
                crate::APP_CODENAME,
            )
        } else {
            format!(
                "{} - Kamafeu Studio v{} ({})",
                project_name,
                crate::APP_VERSION,
                crate::APP_CODENAME
            )
        };
        #[cfg(not(target_arch = "wasm32"))]
        if window_title != self.last_window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title.clone()));
            self.last_window_title = window_title;
        }

        // Keep the editor invariant: every active track owns an editable part.
        let _ = self.current_notes_mut();
        self.refresh_voicebank_oto();
        self.sync_active_track_voicebank();

        self.update_background_tasks(ctx);

        if !self.preferences_state.automatic_check_started {
            self.preferences_state.automatic_check_started = true;
            let frequency = self.config.updates.frequency.as_str();
            if self.config.updates.check_enabled && frequency != "never" {
                let interval = match frequency {
                    "daily" => 86_400,
                    "monthly" => 30 * 86_400,
                    _ => 7 * 86_400,
                };
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|duration| duration.as_secs() as i64)
                    .unwrap_or_default();
                if self
                    .config
                    .updates
                    .last_check_unix
                    .map(|last| now.saturating_sub(last) >= interval)
                    .unwrap_or(true)
                {
                    self.config.updates.last_check_unix = Some(now);
                    self.preferences_state.request_update_check();
                    self.persist_config();
                }
            }
        }
        self.preferences_state.poll_update_check();
        if matches!(
            self.preferences_state.update_result,
            Some(Ok(ref release)) if crate::updater::is_newer(&release.tag_name, crate::APP_VERSION)
        ) {
            self.preferences_window_open = true;
            self.preferences_tab = 10;
            if self.config.updates.automatic_download
                && !self.preferences_state.update_opened_automatically
            {
                if let Some(Ok(release)) = self.preferences_state.update_result.as_ref() {
                    crate::gui::open_external_url(&release.html_url);
                }
                self.preferences_state.update_opened_automatically = true;
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            let mut pending = Vec::new();
            if let Ok(mut queue) = crate::gui::project_files::web_file_queue().lock() {
                if !queue.is_empty() {
                    pending = std::mem::take(&mut *queue);
                }
            }
            for (name, bytes) in pending {
                self.open_project_from_bytes(&name, &bytes);
            }
        }

        // Process dropped files (Drag & Drop)
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped.is_empty() {
            for dropped_file in dropped {
                if let Some(bytes) = dropped_file.bytes {
                    self.open_project_from_bytes(&dropped_file.name, &bytes);
                } else if let Some(path) = dropped_file.path {
                    self.open_project_from_path(&path);
                }
            }
        }

        self.update_keyboard_shortcuts(ctx);

        self.update_editor_panels(ctx);

        self.update_editor_canvas(ctx);

        self.draw_mini_log_window(ctx);

        self.render_dialogs(ctx);

        self.show_exit_confirmation(ctx);

        self.draw_export_notification_toast(ctx);
        self.draw_panel_tips_bubble(ctx);
        self.draw_no_phonemizer_warning_bubble(ctx);

        #[cfg(not(target_arch = "wasm32"))]
        {
            self.autosave_recovery_snapshot_if_due();
            if self.is_dirty && self.config.workflow.auto_save_enabled {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
        }

        self.update_activity();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.audio_player.stop();
        self.audio_player.stop_note_preview();
    }
}

impl KamafeuStudioApp {
    pub(crate) fn animation_policy(&self) -> crate::gui::animation::AnimationPolicy {
        let profile = self.config.workflow.render_profile;
        crate::gui::visual_fx::set_glow_enabled(profile.allows_glow());
        crate::gui::animation::AnimationPolicy {
            enabled: self.config.workflow.ui_animations_enabled && profile.allows_animations(),
            reduce_motion: self.config.workflow.reduce_motion || !profile.allows_animations(),
            speed: self.config.workflow.ui_animation_speed,
            frame_time_ema_ms: if profile.is_eco() {
                35.0
            } else {
                self.frame_time_ema_ms
            },
        }
    }

    fn show_exit_confirmation(&mut self, ctx: &egui::Context) {
        if !self.exit_confirmation_open {
            return;
        }

        let lang = self.config.language;
        let mut keep_editing = false;
        let mut discard = false;
        let mut save = false;
        egui::Window::new(lang.tr(
            "Salvar alterações antes de fechar",
            "Save changes before closing",
        ))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(lang.tr(
                "Este projeto possui alterações não salvas.",
                "This project has unsaved changes.",
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(lang.tr("Salvar", "Save")).clicked() {
                    save = true;
                }
                if ui.button(lang.tr("Descartar", "Discard")).clicked() {
                    discard = true;
                }
                if ui.button(lang.tr("Cancelar", "Cancel")).clicked() {
                    keep_editing = true;
                }
            });
        });

        if keep_editing {
            self.exit_confirmation_open = false;
            self.pending_project_action = None;
        } else if save {
            self.save_project();
            // A failed or cancelled Save As must return to the project rather
            // than silently dropping edits.
            if !self.is_dirty {
                self.exit_confirmation_open = false;
                if let Some(action) = self.pending_project_action.take() {
                    self.apply_project_action(action);
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        } else if discard {
            self.exit_confirmation_open = false;
            self.is_dirty = false;
            if let Some(action) = self.pending_project_action.take() {
                self.apply_project_action(action);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_input_log_flag_is_disabled_by_default_and_opt_in() {
        assert!(!parse_ui_input_log_flag(None));
        assert!(!parse_ui_input_log_flag(Some("")));
        assert!(!parse_ui_input_log_flag(Some("0")));
        assert!(!parse_ui_input_log_flag(Some("false")));
        assert!(parse_ui_input_log_flag(Some("1")));
        assert!(parse_ui_input_log_flag(Some("true")));
        assert!(parse_ui_input_log_flag(Some("ON")));
    }

    #[test]
    fn applied_style_key_tracks_layout_and_animation_time_changes() {
        let a = AppliedStyleKey::new(false, 0.16);
        let b = AppliedStyleKey::new(false, 0.16);
        let c = AppliedStyleKey::new(true, 0.16);
        let d = AppliedStyleKey::new(false, 0.0);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
    }
}
