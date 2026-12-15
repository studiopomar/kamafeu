mod arrangement_dock;
mod inspector_dock;
mod mobile;
mod status_bar;

use crate::gui::toolbar::draw_unified_toolbar;
use crate::gui::KamafeuStudioApp;
use eframe::egui::{self, Frame, SidePanel, TopBottomPanel};

impl KamafeuStudioApp {
    pub(super) fn update_editor_panels(&mut self, ctx: &egui::Context) {
        self.audio_player
            .set_master_fx(&self.project.master_fx.clone().unwrap_or_default());
        self.render_menu_bar(ctx);

        let is_modular = self.config.layout.modular_workspace;
        let toolbar_fill = self.config.theme.elevated_surface_c32();
        let toolbar_hairline = egui::Stroke::new(
            0.7_f32,
            self.config
                .theme
                .c32_alpha(self.config.theme.grid_line_sub, 0.50),
        );
        self.transport_state.motion = self.animation_policy().allows_motion();
        self.transport_state.busy = self.render_rx.is_some() || self.export_rx.is_some();
        let mut draw_toolbar = |ui: &mut egui::Ui| {
            let transport_active = self.transport_is_active();
            let bpm_before = self.project.bpm;
            let follow_before = (
                self.piano_roll_state.vertical_follow_smoothing_ms,
                self.piano_roll_state.horizontal_follow_smoothing_ms,
                self.piano_roll_state.follow_cursor_pct,
                self.piano_roll_state.follow_min_pct,
                self.piano_roll_state.follow_max_pct,
            );

            let lang = self.config.language;
            let actions = draw_unified_toolbar(
                ui,
                &self.config.theme,
                lang,
                &mut self.transport_state,
                transport_active,
                &mut self.render_log_window_open,
                &mut self.piano_roll_state,
            );
            if actions.open_autopitch {
                self.autopitch_window_open = true;
            }
            let follow_after = (
                self.piano_roll_state.vertical_follow_smoothing_ms,
                self.piano_roll_state.horizontal_follow_smoothing_ms,
                self.piano_roll_state.follow_cursor_pct,
                self.piano_roll_state.follow_min_pct,
                self.piano_roll_state.follow_max_pct,
            );
            if follow_after != follow_before {
                self.config.layout.vertical_follow_smoothing_ms = follow_after.0;
                self.config.layout.horizontal_follow_smoothing_ms = follow_after.1;
                self.config.layout.follow_cursor_pct = follow_after.2;
                self.config.layout.follow_min_pct = follow_after.3;
                self.config.layout.follow_max_pct = follow_after.4;
                self.persist_config();
            }

            if actions.quantize_snap {
                self.quantize_positions();
            }
            if actions.fix_overlaps {
                self.fix_overlapping_notes();
            }

            self.audio_player
                .set_volume(self.transport_state.master_volume);

            let requested_bpm = self.transport_state.bpm;
            if (requested_bpm - bpm_before).abs() > f64::EPSILON {
                let was_active = self.transport_is_active();
                if was_active {
                    self.pause_audio();
                }
                if let Some(time_scale) = self.project.set_bpm_preserving_beats(requested_bpm) {
                    self.piano_roll_state.playhead_ms *= time_scale;
                    self.playback_start_offset_ms *= time_scale;
                    self.transport_state.bpm = self.project.bpm;
                    self.transport_state.status_message = if was_active {
                        if lang.is_en() {
                            format!("BPM changed to {:.0}; playback stopped", self.project.bpm)
                        } else {
                            format!(
                                "BPM alterado para {:.0}; reprodução interrompida",
                                self.project.bpm
                            )
                        }
                    } else {
                        if lang.is_en() {
                            format!("BPM changed to {:.0}", self.project.bpm)
                        } else {
                            format!("BPM alterado para {:.0}", self.project.bpm)
                        }
                    };
                } else {
                    self.transport_state.bpm = self.project.bpm;
                    self.transport_state.status_message =
                        lang.tr("BPM inválido", "Invalid BPM").to_string();
                }
            }

            if actions.play {
                if transport_active {
                    self.pause_audio();
                } else {
                    self.play_current_track();
                }
            }

            if actions.stop {
                self.stop_audio();
            }

            if actions.export_wav {
                self.export_wav();
            }
        };
        // Portrait tablets and phones use the touch-first navigation instead of
        // squeezing desktop side panels into an unusable column.
        let is_mobile = super::touch_first_layout(ctx);

        if is_mobile {
            TopBottomPanel::top("top_unified_control_panel")
                .exact_height(52.0)
                .frame(Frame::none().fill(toolbar_fill))
                .show(ctx, |ui| {
                    draw_toolbar(ui);
                    let rect = ui.max_rect();
                    ui.painter()
                        .line_segment([rect.left_bottom(), rect.right_bottom()], toolbar_hairline);
                });

            self.render_mobile_bottom_bar(ctx);
            return;
        }

        TopBottomPanel::top("top_unified_control_panel")
            .exact_height(44.0)
            .frame(Frame::none().fill(toolbar_fill))
            .show(ctx, |ui| {
                draw_toolbar(ui);
                let rect = ui.max_rect();
                ui.painter()
                    .line_segment([rect.left_bottom(), rect.right_bottom()], toolbar_hairline);
            });

        self.draw_global_status_bar(ctx);

        let vocal_mode_params_before = self.vocal_mode_params.clone();
        if !is_mobile && !is_modular {
            let rail_bg = self.config.theme.bg_panel_c32();
            let rail_accent = self.config.theme.accent_c32();
            let rail_muted = self.config.theme.text_muted_c32();
            let rail_border = self.config.theme.card_stroke();
            let lang = self.config.language;
            SidePanel::right("synthv_navigation_rail")
                .exact_width(42.0)
                .frame(Frame::none().fill(rail_bg).stroke(rail_border))
                .show(ctx, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 5.0);
                    let rail_button =
                        |ui: &mut egui::Ui, icon: &str, active: bool, tooltip: &str| {
                            ui.add_sized(
                                [34.0, 34.0],
                                egui::Button::new(egui::RichText::new(icon).color(if active {
                                    rail_accent
                                } else {
                                    rail_muted
                                }))
                                .fill(if active {
                                    rail_accent.linear_multiply(0.20)
                                } else {
                                    egui::Color32::TRANSPARENT
                                })
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if active { rail_accent } else { rail_bg },
                                )),
                            )
                            .on_hover_text(tooltip)
                        };
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);

                        // Right dock pages: the rail is the only switcher.
                        for (tab, icon, tooltip) in [
                            (
                                0_u8,
                                "♩",
                                lang.tr(
                                    "Inspetor: voz, nota e motor (Cmd+B)",
                                    "Inspector: voice, note and engine (Cmd+B)",
                                ),
                            ),
                            (1_u8, "◈", lang.tr("Efeitos da faixa", "Track effects")),
                        ] {
                            let active = self.piano_roll_state.show_inspector
                                && self.config.layout.right_dock_tab == tab;
                            let response = rail_button(ui, icon, active, tooltip);
                            if tab == 0 {
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        egui::Id::new("panel_btn_inspector"),
                                        response.rect,
                                    )
                                });
                            }
                            if response.clicked() {
                                let show = !active;
                                self.piano_roll_state.show_inspector = show;
                                self.config.layout.show_inspector = show;
                                self.config.layout.right_dock_tab = tab;
                                if show {
                                    self.piano_roll_state.is_maximized = false;
                                }
                                self.persist_config();
                            }
                        }

                        ui.add_space(4.0);
                        ui.separator();

                        // Editor panels around the piano roll.
                        let arrangement_active = self.piano_roll_state.show_arrangement_view;
                        let response = rail_button(
                            ui,
                            "▤",
                            arrangement_active,
                            lang.tr("Arranjo e faixas (A)", "Arrangement & tracks (A)"),
                        );
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::new("panel_btn_arrangement"), response.rect)
                        });
                        if response.clicked() {
                            self.piano_roll_state.show_arrangement_view = !arrangement_active;
                            self.config.layout.show_arrangement_view = !arrangement_active;
                            if !arrangement_active {
                                self.piano_roll_state.is_maximized = false;
                            }
                            self.persist_config();
                        }

                        let parameters_active = self.piano_roll_state.show_parameters_drawer;
                        let response = rail_button(
                            ui,
                            "∿",
                            parameters_active,
                            lang.tr(
                                "Parâmetros e expressões (Tab)",
                                "Parameters & expressions (Tab)",
                            ),
                        );
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::new("panel_btn_drawer"), response.rect)
                        });
                        if response.clicked() {
                            self.piano_roll_state.show_parameters_drawer = !parameters_active;
                            self.config.layout.show_parameters_drawer = !parameters_active;
                            if !parameters_active {
                                self.piano_roll_state.is_maximized = false;
                            }
                            self.persist_config();
                        }

                        let phonemes_active = self.piano_roll_state.show_phoneme_ruler;
                        let response = rail_button(
                            ui,
                            "Aa",
                            phonemes_active,
                            lang.tr(
                                "Régua de fonemas e oto.ini (Alt+O)",
                                "Phoneme & oto.ini ruler (Alt+O)",
                            ),
                        );
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(egui::Id::new("panel_btn_phonemes"), response.rect)
                        });
                        if response.clicked() {
                            self.piano_roll_state.show_phoneme_ruler = !phonemes_active;
                            self.config.layout.show_phoneme_ruler = !phonemes_active;
                            if !phonemes_active {
                                self.piano_roll_state.is_maximized = false;
                            }
                            self.persist_config();
                        }

                        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                            ui.add_space(6.0);
                            if rail_button(ui, "⚙", false, lang.tr("Preferências", "Preferences"))
                                .clicked()
                            {
                                self.preferences_window_open = true;
                            }
                        });
                    });
                });
        }

        if self.piano_roll_state.show_inspector && !self.piano_roll_state.is_maximized {
            let is_modular = self.config.layout.modular_workspace;
            let inspector_title = self.config.language.tr("Inspetor", "Inspector");
            let bg_panel = self.config.theme.bg_panel_c32();
            let inspector_rounding = self.config.theme.ui_rounding();
            let inspector_stroke = self.config.theme.card_stroke();
            let inspector_default_width = self.config.layout.right_dock_width;
            let inspector_snap = match self.workspace_snap_rect.take() {
                Some((crate::gui::workspace::WorkspacePane::Inspector, rect)) if is_modular => {
                    Some(rect)
                }
                other => {
                    self.workspace_snap_rect = other;
                    None
                }
            };
            let mut inspector_snap_after = None;
            let mut inspector_resized_width = None;

            let mut draw_inspector = |ui: &mut egui::Ui| {
                // In the docked layout the navigation rail switches pages;
                // floating (modular) windows have no rail, so keep tabs there.
                if is_modular {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(
                                self.config.layout.right_dock_tab == 0,
                                self.config.language.tr("Inspetor", "Inspector"),
                            )
                            .clicked()
                        {
                            self.config.layout.right_dock_tab = 0;
                        }
                        if ui
                            .selectable_label(self.config.layout.right_dock_tab == 1, "FX")
                            .clicked()
                        {
                            self.config.layout.right_dock_tab = 1;
                        }
                    });
                    ui.separator();
                }
                if self.config.layout.right_dock_tab == 0 {
                    self.draw_inspector_inner(ui);
                } else {
                    let mut close = false;
                    let target = self.active_track_index;
                    let rack_state = &mut self.fx_rack_dialog_state;
                    rack_state.target_track = Some(target);
                    let mut track_fx = self
                        .project
                        .tracks
                        .get(target)
                        .and_then(|track| track.fx_rack.clone())
                        .unwrap_or_default();
                    let original_fx = track_fx.clone();
                    crate::gui::fx_rack_ui::render_fx_rack_ui(
                        ui,
                        self.config.language,
                        &self.config.theme,
                        self.config.language.tr("Efeitos da faixa", "Track effects"),
                        rack_state,
                        &self.project.tracks,
                        &mut track_fx,
                        &mut close,
                    );
                    if track_fx != original_fx {
                        if let Some(track) = self.project.tracks.get_mut(target) {
                            track.fx_rack = Some(track_fx);
                        }
                        self.is_dirty = true;
                        self.fx_preview_refresh_pending = true;
                    }
                }
            };

            if is_modular {
                let mut window = egui::Window::new(inspector_title)
                    .id(egui::Id::new("workspace_inspector"))
                    .default_pos((900.0, 110.0))
                    .default_size((260.0, 560.0))
                    .min_width(180.0)
                    .frame(
                        Frame::none()
                            .fill(bg_panel)
                            .rounding(inspector_rounding)
                            .stroke(inspector_stroke),
                    );
                if let Some(rect) = inspector_snap {
                    window = window.fixed_rect(rect);
                }
                if let Some(response) = window.show(ctx, &mut draw_inspector) {
                    if response.response.drag_stopped() {
                        inspector_snap_after = crate::gui::workspace::snap_target(
                            response.response.rect,
                            ctx.available_rect(),
                            20.0,
                        );
                    }
                }
            } else {
                let response = SidePanel::right("right_inspector_panel")
                    .resizable(true)
                    .default_width(inspector_default_width)
                    .min_width(180.0)
                    .max_width(300.0)
                    .frame(Frame::none().fill(bg_panel).stroke(inspector_stroke))
                    .show(ctx, &mut draw_inspector);
                if response.response.drag_stopped() {
                    inspector_resized_width = Some(response.response.rect.width());
                }
            }
            drop(draw_inspector);
            if let Some(width) = inspector_resized_width {
                self.config.layout.right_dock_width = width;
                self.persist_config();
            }
            if inspector_snap_after.is_some() {
                self.workspace_snap_rect = inspector_snap_after
                    .map(|rect| (crate::gui::workspace::WorkspacePane::Inspector, rect));
            }
        }

        if self.vocal_mode_params != vocal_mode_params_before && self.transport_is_active() {
            let lang = self.config.language;
            self.pause_audio();
            self.transport_state.status_message = lang
                .tr(
                    "Predefinição alterada; prévia pronta para renderizar novamente",
                    "Preset changed; preview ready to re-render",
                )
                .to_string();
        }

        if self.piano_roll_state.show_arrangement_view && !self.piano_roll_state.is_maximized {
            let is_modular = self.config.layout.modular_workspace;
            let arrangement_title = self
                .config
                .language
                .tr("Arranjo e faixas", "Arrangement & Tracks");
            let bg_panel = self.config.theme.bg_panel_c32();
            let border_stroke = self.config.theme.active_border_stroke();
            let track_rows = self.project.tracks.len().max(1) as f32;
            let natural_arrangement_height = (75.0 + 68.0 * track_rows).clamp(150.0, 420.0);
            let saved_arrangement_height = self.config.layout.arrangement_height;
            let arrangement_default_height = if (150.0..=450.0).contains(&saved_arrangement_height)
            {
                saved_arrangement_height
            } else {
                natural_arrangement_height
            };

            let mut draw_arrangement = |ui: &mut egui::Ui| {
                self.draw_arrangement_inner(ui);
            };
            if is_modular {
                egui::Window::new(arrangement_title)
                    .id(egui::Id::new("workspace_arrangement"))
                    .default_pos((40.0, 90.0))
                    .default_size((820.0, 260.0))
                    .min_size((360.0, 120.0))
                    .frame(Frame::none().fill(bg_panel).stroke(border_stroke))
                    .show(ctx, &mut draw_arrangement);
            } else {
                let response = TopBottomPanel::top("synthv_arrangement_panel")
                    .resizable(true)
                    .default_height(arrangement_default_height)
                    .height_range(150.0..=450.0)
                    .frame(Frame::none().fill(bg_panel).stroke(border_stroke))
                    .show(ctx, &mut draw_arrangement);
                drop(draw_arrangement);
                if response.response.drag_stopped() {
                    self.config.layout.arrangement_height = response.response.rect.height();
                    self.persist_config();
                }
            }
        }

        if self.config.layout.show_bottom_dock {
            let fill = self.config.theme.bg_panel_c32();
            let response = TopBottomPanel::bottom("editor_analysis_dock")
                .resizable(true)
                .default_height(self.config.layout.bottom_dock_height)
                .height_range(100.0..=360.0)
                .frame(
                    Frame::none()
                        .fill(fill)
                        .stroke(self.config.theme.card_stroke()),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(
                                self.config.layout.bottom_dock_tab == 0,
                                self.config.language.tr("Mixer", "Mixer"),
                            )
                            .clicked()
                        {
                            self.config.layout.bottom_dock_tab = 0;
                        }
                        if ui
                            .selectable_label(
                                self.config.layout.bottom_dock_tab == 1,
                                self.config.language.tr("Harmonia", "Harmony"),
                            )
                            .clicked()
                        {
                            self.config.layout.bottom_dock_tab = 1;
                        }
                        if ui
                            .small_button("×")
                            .on_hover_text(
                                self.config.language.tr("Recolher painel", "Collapse panel"),
                            )
                            .clicked()
                        {
                            self.config.layout.show_bottom_dock = false;
                            self.persist_config();
                        }
                    });
                    ui.separator();
                    match self.config.layout.bottom_dock_tab {
                        0 => {
                            egui::ScrollArea::horizontal()
                                .id_salt("mixer_track_strips_h")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let mixer_tracks_before = self.project.tracks.clone();
                                        let mut mix_changed = false;
                                        let mut select_track_clicked = None;
                                        for (index, track) in
                                            self.project.tracks.iter_mut().enumerate()
                                        {
                                            let is_active_track = self.active_track_index == index;
                                            let strip_bg = if is_active_track {
                                                self.config
                                                    .theme
                                                    .c32_alpha(self.config.theme.accent_color, 0.12)
                                            } else {
                                                self.config
                                                    .theme
                                                    .c32_alpha(self.config.theme.bg_panel, 0.75)
                                            };
                                            let border_color = if is_active_track {
                                                self.config.theme.accent_c32()
                                            } else {
                                                self.config
                                                    .theme
                                                    .c32_alpha(self.config.theme.grid_line_sub, 0.4)
                                            };

                                            egui::Frame::none()
                                                .fill(strip_bg)
                                                .stroke(egui::Stroke::new(1.0_f32, border_color))
                                                .rounding(egui::Rounding::same(6.0))
                                                .inner_margin(egui::Margin::symmetric(6.0, 6.0))
                                                .show(ui, |ui| {
                                                    ui.set_width(118.0);
                                                    ui.vertical_centered(|ui| {
                                                        // Track Title / Number
                                                        let track_num = format!("#{}", index + 1);
                                                        let header_resp = ui.horizontal(|ui| {
                                                            ui.label(
                                                                egui::RichText::new(track_num)
                                                                    .size(9.0)
                                                                    .color(
                                                                        self.config
                                                                            .theme
                                                                            .text_muted_c32(),
                                                                    ),
                                                            );
                                                            ui.label(
                                                                egui::RichText::new(&track.name)
                                                                    .strong()
                                                                    .size(11.0)
                                                                    .color(
                                                                        self.config
                                                                            .theme
                                                                            .text_primary_c32(),
                                                                    ),
                                                            );
                                                        });
                                                        if header_resp
                                                            .response
                                                            .interact(egui::Sense::click())
                                                            .clicked()
                                                        {
                                                            select_track_clicked = Some(index);
                                                        }

                                                        ui.add_space(2.0);

                                                        // Mute, Solo & FX buttons
                                                        ui.horizontal(|ui| {
                                                            let m_bg = if track.mute {
                                                                self.config.theme.danger_c32()
                                                            } else {
                                                                self.config.theme.c32_alpha(
                                                                    self.config.theme.bg_canvas,
                                                                    0.6,
                                                                )
                                                            };
                                                            let m_btn = egui::Button::new(
                                                                egui::RichText::new("M")
                                                                    .strong()
                                                                    .size(10.0)
                                                                    .color(if track.mute {
                                                                        egui::Color32::WHITE
                                                                    } else {
                                                                        self.config
                                                                            .theme
                                                                            .text_muted_c32()
                                                                    }),
                                                            )
                                                            .min_size(egui::Vec2::new(22.0, 18.0))
                                                            .fill(m_bg)
                                                            .rounding(egui::Rounding::same(3.0));
                                                            if ui.add(m_btn).clicked() {
                                                                track.mute = !track.mute;
                                                                mix_changed = true;
                                                            }

                                                            let s_bg = if track.solo {
                                                                self.config.theme.warning_c32()
                                                            } else {
                                                                self.config.theme.c32_alpha(
                                                                    self.config.theme.bg_canvas,
                                                                    0.6,
                                                                )
                                                            };
                                                            let s_btn = egui::Button::new(
                                                                egui::RichText::new("S")
                                                                    .strong()
                                                                    .size(10.0)
                                                                    .color(if track.solo {
                                                                        egui::Color32::BLACK
                                                                    } else {
                                                                        self.config
                                                                            .theme
                                                                            .text_muted_c32()
                                                                    }),
                                                            )
                                                            .min_size(egui::Vec2::new(22.0, 18.0))
                                                            .fill(s_bg)
                                                            .rounding(egui::Rounding::same(3.0));
                                                            if ui.add(s_btn).clicked() {
                                                                track.solo = !track.solo;
                                                                mix_changed = true;
                                                            }

                                                            let fx_btn = egui::Button::new(
                                                                egui::RichText::new("FX")
                                                                    .size(9.0)
                                                                    .color(
                                                                        self.config
                                                                            .theme
                                                                            .accent_c32(),
                                                                    ),
                                                            )
                                                            .min_size(egui::Vec2::new(26.0, 18.0))
                                                            .rounding(egui::Rounding::same(3.0));
                                                            if ui.add(fx_btn).clicked() {
                                                                self.active_track_index = index;
                                                                self.config.layout.right_dock_tab =
                                                                    1;
                                                            }
                                                        });

                                                        ui.add_space(4.0);

                                                        // Pan Slider
                                                        mix_changed |= ui
                                                            .add_sized(
                                                                [106.0, 16.0],
                                                                egui::Slider::new(
                                                                    &mut track.pan,
                                                                    -1.0..=1.0,
                                                                )
                                                                .show_value(false)
                                                                .prefix("Pan: "),
                                                            )
                                                            .changed();

                                                        ui.add_space(2.0);

                                                        // Volume Slider
                                                        mix_changed |= ui
                                                            .add_sized(
                                                                [106.0, 18.0],
                                                                egui::Slider::new(
                                                                    &mut track.volume_db,
                                                                    -60.0..=12.0,
                                                                )
                                                                .suffix(" dB"),
                                                            )
                                                            .changed();

                                                        ui.add_space(2.0);

                                                        // Track VU Meter
                                                        let track_meter = self
                                                            .piano_roll_state
                                                            .arrangement_track_meters
                                                            .get(index);
                                                        let level = track_meter
                                                            .map(|m| m.level)
                                                            .unwrap_or(0.0);
                                                        let peak = track_meter
                                                            .map(|m| m.peak)
                                                            .unwrap_or(0.0);
                                                        let (meter_rect, _) = ui
                                                            .allocate_exact_size(
                                                                egui::Vec2::new(106.0, 6.0),
                                                                egui::Sense::hover(),
                                                            );
                                                        let painter = ui.painter_at(meter_rect);
                                                        let palette =
                                                            crate::gui::visual_fx::MeterPalette {
                                                                low: self.config.theme.meter_c32(),
                                                                mid: self
                                                                    .config
                                                                    .theme
                                                                    .warning_c32(),
                                                                high: self
                                                                    .config
                                                                    .theme
                                                                    .danger_c32(),
                                                                off: self.config.theme.c32_alpha(
                                                                    self.config.theme.grid_line_sub,
                                                                    0.22,
                                                                ),
                                                            };
                                                        crate::gui::visual_fx::paint_led_meter(
                                                            &painter, meter_rect, level, peak,
                                                            &palette,
                                                        );
                                                    });
                                                });
                                        }

                                        if let Some(idx) = select_track_clicked {
                                            self.active_track_index = idx;
                                            self.sync_active_track_voicebank();
                                        }

                                        if mix_changed {
                                            let mut before = self.project.clone();
                                            before.tracks = mixer_tracks_before;
                                            if ui.input(|i| {
                                                i.pointer.primary_down()
                                                    || i.pointer.secondary_down()
                                            }) {
                                                self.pending_edit_snapshot.get_or_insert(before);
                                            } else {
                                                self.undo_manager.push_state(
                                                    self.pending_edit_snapshot
                                                        .take()
                                                        .unwrap_or(before),
                                                );
                                            }
                                            self.is_dirty = true;
                                            self.fx_preview_refresh_pending = true;
                                        }

                                        // Master Channel Strip
                                        egui::Frame::none()
                                            .fill(
                                                self.config
                                                    .theme
                                                    .c32_alpha(self.config.theme.bg_header, 0.85),
                                            )
                                            .stroke(egui::Stroke::new(
                                                1.5_f32,
                                                self.config.theme.accent_c32(),
                                            ))
                                            .rounding(egui::Rounding::same(6.0))
                                            .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                                            .show(ui, |ui| {
                                                ui.set_width(136.0);
                                                ui.vertical_centered(|ui| {
                                                    ui.label(
                                                        egui::RichText::new("MASTER")
                                                            .strong()
                                                            .size(11.0)
                                                            .color(self.config.theme.accent_c32()),
                                                    );

                                                    ui.add_space(2.0);

                                                    // Live Scope preview in master mixer channel
                                                    let (scope_rect, _) = ui.allocate_exact_size(
                                                        egui::Vec2::new(120.0, 24.0),
                                                        egui::Sense::hover(),
                                                    );
                                                    let painter = ui.painter_at(scope_rect);
                                                    crate::gui::visual_fx::paint_vertical_gradient(
                                                        &painter,
                                                        scope_rect,
                                                        self.config.theme.c32_alpha(
                                                            self.config.theme.bg_canvas,
                                                            0.95,
                                                        ),
                                                        self.config.theme.c32_alpha(
                                                            self.config.theme.bg_header,
                                                            0.95,
                                                        ),
                                                    );
                                                    crate::gui::visual_fx::paint_scope(
                                                        &painter,
                                                        scope_rect.shrink(1.0),
                                                        &self.transport_state.scope,
                                                        self.config.theme.waveform_c32(),
                                                        1.5,
                                                    );
                                                    painter.rect_stroke(
                                                        scope_rect,
                                                        self.config.theme.ui_rounding(),
                                                        egui::Stroke::new(
                                                            1.0_f32,
                                                            self.config.theme.c32_alpha(
                                                                self.config.theme.grid_line_sub,
                                                                0.6,
                                                            ),
                                                        ),
                                                    );

                                                    ui.add_space(4.0);

                                                    ui.add_sized(
                                                        [120.0, 18.0],
                                                        egui::Slider::new(
                                                            &mut self.transport_state.master_volume,
                                                            0.0..=2.0,
                                                        )
                                                        .prefix("Vol: "),
                                                    );

                                                    ui.add_space(2.0);

                                                    // Master Stereo LED Meter
                                                    let (meter_rect_l, _) = ui.allocate_exact_size(
                                                        egui::Vec2::new(120.0, 4.0),
                                                        egui::Sense::hover(),
                                                    );
                                                    let painter_l = ui.painter_at(meter_rect_l);
                                                    let (meter_rect_r, _) = ui.allocate_exact_size(
                                                        egui::Vec2::new(120.0, 4.0),
                                                        egui::Sense::hover(),
                                                    );
                                                    let painter_r = ui.painter_at(meter_rect_r);
                                                    let palette =
                                                        crate::gui::visual_fx::MeterPalette {
                                                            low: self.config.theme.meter_c32(),
                                                            mid: self.config.theme.warning_c32(),
                                                            high: self.config.theme.danger_c32(),
                                                            off: self.config.theme.c32_alpha(
                                                                self.config.theme.grid_line_sub,
                                                                0.22,
                                                            ),
                                                        };
                                                    crate::gui::visual_fx::paint_led_meter(
                                                        &painter_l,
                                                        meter_rect_l,
                                                        self.transport_state.vu_level_l,
                                                        self.transport_state.vu_peak_l,
                                                        &palette,
                                                    );
                                                    crate::gui::visual_fx::paint_led_meter(
                                                        &painter_r,
                                                        meter_rect_r,
                                                        self.transport_state.vu_level_r,
                                                        self.transport_state.vu_peak_r,
                                                        &palette,
                                                    );
                                                });
                                            });
                                    });
                                });
                        }
                        _ => self.draw_project_harmony(ui),
                    }
                });
            if response.response.drag_stopped() {
                self.config.layout.bottom_dock_height = response.response.rect.height();
                self.persist_config();
            }
        }

        if self.fx_preview_refresh_pending && !ctx.input(|input| input.pointer.primary_down()) {
            self.fx_preview_refresh_pending = false;
            if self.transport_is_active() {
                self.pause_audio();
                self.play_current_track();
            }
        }
    }
}
