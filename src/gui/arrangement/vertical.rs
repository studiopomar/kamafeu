use super::*;
use eframe::egui::{Color32, RichText, Rounding};

pub fn draw_arrangement_view(ui: &mut egui::Ui, ctx: &mut ArrangementContext<'_>) -> bool {
    let mut changed = false;
    let mut add_vocal_track_clicked = false;
    ctx.track_meters
        .resize(ctx.tracks.len(), ArrangementMeterState::default());

    let show_track_mixer_id = ui.id().with("arrangement_show_track_mixer");
    let mut show_track_mixer = ui.ctx().data_mut(|d| {
        d.get_persisted::<bool>(show_track_mixer_id)
            .unwrap_or(false)
    });

    let theme = ctx.theme;
    let lang = ctx.lang;
    let bpm = ctx.bpm;
    let playing = ctx.is_playing;
    let available_singers = ctx.available_singers;

    ui.horizontal(|ui| {
        ui.heading(
            RichText::new(lang.tr("Arranjo", "Arrangement"))
                .size(13.0)
                .strong()
                .color(theme.text_primary_c32()),
        );

        if ui
            .button(
                RichText::new(lang.tr("+ Faixa", "+ Track"))
                    .size(10.0)
                    .strong(),
            )
            .on_hover_text(lang.tr("Nova faixa", "New track"))
            .clicked()
        {
            add_vocal_track_clicked = true;
        }

        let badge_text = if ctx.tracks.len() == 1 {
            lang.tr("1 faixa", "1 track").to_string()
        } else {
            format!("{} {}", ctx.tracks.len(), lang.tr("faixas", "tracks"))
        };
        let (badge_rect, _) = ui.allocate_exact_size(
            Vec2::new(badge_text.len() as f32 * 6.0 + 12.0, 16.0),
            egui::Sense::hover(),
        );
        ui.painter()
            .rect_filled(badge_rect, Rounding::same(8.0), theme.bg_canvas_c32());
        ui.painter().text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            badge_text,
            egui::FontId::proportional(9.0),
            theme.text_muted_c32(),
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(RichText::new(lang.tr("FX Master", "Master FX")).size(10.0))
                .on_hover_text(lang.tr(
                    "Abrir rack de efeitos do master",
                    "Open master effects rack",
                ))
                .clicked()
            {
                ctx.fx_rack_dialog_state.target_track = None;
                ctx.fx_rack_dialog_state.is_open = true;
            }

            let mixer_btn = ui
                .selectable_label(
                    show_track_mixer,
                    RichText::new(lang.tr("🎚 Mixer", "🎚 Mixer")).size(10.0),
                )
                .on_hover_text(lang.tr(
                    "Alternar mixer rápido e EQ de faixas no arranjo",
                    "Toggle quick track mixer and EQ in arrangement",
                ));
            if mixer_btn.clicked() {
                show_track_mixer = !show_track_mixer;
                ui.ctx()
                    .data_mut(|d| d.insert_persisted(show_track_mixer_id, show_track_mixer));
            }
        });
    });
    if add_vocal_track_clicked {
        ctx.add_vocal_track();
        changed = true;
    }
    let tracks = &mut *ctx.tracks;
    let parts = &mut *ctx.parts;
    let waves = &mut *ctx.wave_parts;
    let active = &mut *ctx.active_track_index;
    let active_part_index = &mut *ctx.active_part_index;
    let playhead = &mut *ctx.playhead_ms;
    let zoom = &mut *ctx.px_per_ms;
    let scroll_x = &mut *ctx.horizontal_scroll_offset;
    let scroll_y = &mut *ctx.vertical_scroll_offset;
    let manual = &mut *ctx.horizontal_follow_user_override;
    let drag = &mut *ctx.drag_track;
    let meters = &mut *ctx.track_meters;
    let fx = &mut *ctx.fx_rack_dialog_state;
    let master = &mut *ctx.master_fx;
    let singer_to_activate = &mut *ctx.singer_to_activate;
    meters.resize(tracks.len(), ArrangementMeterState::default());
    let widths_id = ui.id().with("track_column_widths");
    let default_width =
        ((ui.available_width() - 32.0) / tracks.len().max(1) as f32).clamp(72.0, 160.0);
    let mut widths = ui
        .ctx()
        .data_mut(|d| d.get_persisted::<Vec<f32>>(widths_id).unwrap_or_default());
    widths.resize(tracks.len(), default_width);
    let mut common_width = widths.first().copied().unwrap_or(default_width);
    ui.horizontal(|ui| {
        if ui
            .small_button(lang.tr("Ajustar", "Fit"))
            .on_hover_text(lang.tr(
                "Ajustar largura das faixas para preencher a janela",
                "Fit track widths to fill window",
            ))
            .clicked()
        {
            let fit_w =
                ((ui.available_width() - 36.0) / tracks.len().max(1) as f32).clamp(64.0, 480.0);
            widths.fill(fit_w);
        }
        if ui
            .small_button(lang.tr("Padrão", "Reset"))
            .on_hover_text(lang.tr(
                "Redefinir larguras das faixas para o padrão",
                "Reset track widths to default",
            ))
            .clicked()
        {
            widths.fill(default_width);
        }

        ui.spacing_mut().slider_width = 56.0;
        if ui
            .add(egui::Slider::new(&mut common_width, 48.0..=600.0).show_value(false))
            .on_hover_text(format!(
                "{} {:.0}px",
                lang.tr("Largura:", "Width:"),
                common_width
            ))
            .changed()
        {
            widths.fill(common_width);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button("🔍+")
                .on_hover_text(lang.tr("Aumentar zoom vertical", "Zoom in vertically"))
                .clicked()
            {
                *zoom = (*zoom * 1.25).clamp(0.005, 0.5);
                *manual = true;
            }
            if ui
                .small_button("🔍-")
                .on_hover_text(lang.tr("Diminuir zoom vertical", "Zoom out vertically"))
                .clicked()
            {
                *zoom = (*zoom / 1.25).clamp(0.005, 0.5);
                *manual = true;
            }
        });
    });
    let offsets: Vec<f32> = widths
        .iter()
        .scan(0.0, |sum, &w| {
            let x = *sum;
            *sum += w;
            Some(x)
        })
        .collect();
    let total_width: f32 = widths.iter().sum();
    let overflow = (total_width - (ui.available_width() - 32.0)).max(0.0);
    if overflow > 0.0 {
        if ui
            .add(egui::Slider::new(scroll_x, 0.0..=overflow).show_value(false))
            .on_hover_text(lang.tr("Faixas", "Tracks"))
            .changed()
        {
            *manual = true;
        }
    }
    let timeline_height_ratio_id = ui.id().with("arrangement_timeline_height_ratio");
    let mut timeline_ratio = ui.ctx().data_mut(|d| {
        d.get_persisted::<f32>(timeline_height_ratio_id)
            .unwrap_or(0.55)
    });
    let available_h = ui.available_height();
    let (height, lower_height) = if show_track_mixer {
        let lh =
            (available_h * (1.0 - timeline_ratio)).clamp(90.0, (available_h - 110.0).max(90.0));
        let h = (available_h - lh - 78.0).max(60.0);
        (h, lh)
    } else {
        let h = (available_h - 66.0 - 48.0).max(60.0);
        (h, 0.0)
    };
    let (area, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height + 66.0),
        egui::Sense::hover(),
    );
    let timeline = Rect::from_min_size(
        area.min + Vec2::new(32.0, 66.0),
        Vec2::new(area.width() - 32.0, height),
    );
    let duration = parts
        .iter()
        .map(|p| {
            p.position_ms
                + p.notes
                    .iter()
                    .map(|n| n.position_ms + n.duration_ms)
                    .fold(1000.0, f64::max)
        })
        .chain(waves.iter().map(|w| w.position_ms + w.duration_ms))
        .fold(30000.0, f64::max)
        + 10000.0;
    if ui.input(|i| i.pointer.hover_pos().is_some_and(|p| area.contains(p))) {
        let (delta, modifiers, pointer) = ui.input(|i| {
            (
                if i.modifiers.ctrl || i.modifiers.command {
                    i.raw_scroll_delta
                } else {
                    i.smooth_scroll_delta
                },
                i.modifiers,
                i.pointer.hover_pos(),
            )
        });
        if delta != Vec2::ZERO {
            if modifiers.command || modifiers.ctrl {
                let anchor = pointer
                    .map(|p| (p.y - timeline.top()).clamp(0.0, height))
                    .unwrap_or(height / 2.0);
                let time = (*scroll_y + anchor) / *zoom;
                *zoom = (*zoom * (delta.y * 0.005).exp()).clamp(0.005, 0.5);
                *scroll_y = time * *zoom - anchor;
            } else {
                *scroll_x -= delta.x + if modifiers.shift { delta.y } else { 0.0 };
                if !modifiers.shift {
                    *scroll_y -= delta.y;
                }
            }
            *manual = true;
        }
    }
    if playing && !*manual {
        let y = *playhead as f32 * *zoom;
        if y < *scroll_y || y > *scroll_y + height * 0.85 {
            *scroll_y = (y - height * 0.2).max(0.0);
        }
    }
    *scroll_x = scroll_x.clamp(0.0, (total_width - timeline.width()).max(0.0));
    *scroll_y = scroll_y.clamp(0.0, (duration as f32 * *zoom - height).max(0.0));
    let painter = ui.painter().with_clip_rect(area);
    painter.rect_filled(timeline, 0.0, theme.bg_panel_c32());
    let step = (60000.0 / bpm.max(1.0) * 4.0) as f32;
    for beat in ((*scroll_y / *zoom / step).floor() as usize)
        ..=(((*scroll_y + height) / *zoom / step).ceil() as usize)
    {
        let y = timeline.top() + beat as f32 * step * *zoom - *scroll_y;
        painter.line_segment(
            [Pos2::new(area.left(), y), Pos2::new(area.right(), y)],
            Stroke::new(0.5_f32, theme.grid_line_sub_c32()),
        );
        painter.text(
            Pos2::new(area.left() + 2.0, y),
            egui::Align2::LEFT_TOP,
            format!("{}", beat + 1),
            egui::FontId::monospace(9.0),
            theme.text_muted_c32(),
        );
    }
    let seek = ui.interact(
        Rect::from_min_max(Pos2::new(area.left(), timeline.top()), timeline.max),
        ui.id().with("seek"),
        egui::Sense::click(),
    );
    if seek.clicked() {
        if let Some(p) = seek.interact_pointer_pos() {
            *playhead = ((p.y - timeline.top() + *scroll_y) / *zoom) as f64;
            let track_x = p.x - timeline.left() + *scroll_x;
            for (idx, &off) in offsets.iter().enumerate() {
                let w = widths.get(idx).copied().unwrap_or(default_width);
                if track_x >= off && track_x < off + w {
                    *active = idx;
                    break;
                }
            }
        }
    }
    let mut new_part: Option<(usize, f64)> = None;
    let mut delete_track = None;
    let mut duplicate_track = None;
    let mut reorder = None;
    let track_count = tracks.len();
    for i in 0..track_count {
        let width = widths[i];
        let x = timeline.left() + offsets[i] - *scroll_x;
        if x + width < timeline.left() || x > area.right() {
            continue;
        }
        let track_color = track_color(&tracks[i], i, theme);
        let header = Rect::from_min_size(Pos2::new(x, area.top()), Vec2::new(width, 64.0));
        let header_inner = header.shrink(1.5);
        let is_selected = *active == i;

        let active_t = ui
            .ctx()
            .animate_bool(ui.id().with(("track_active_animation", i)), is_selected);
        let hover_t = ui.ctx().animate_bool(
            ui.id().with(("track_hover_animation", i)),
            header.contains(ui.input(|input| input.pointer.hover_pos().unwrap_or(Pos2::ZERO))),
        );
        if active_t > 0.001 || hover_t > 0.001 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }

        // Fundo do card do cabeçalho da faixa
        let card_bg = if is_selected {
            track_color.gamma_multiply(0.20)
        } else {
            theme.card_bg_c32()
        };
        painter.with_clip_rect(header.intersect(area)).rect_filled(
            header_inner,
            Rounding::same(6.0),
            card_bg,
        );
        let card_stroke = if is_selected {
            Stroke::new(1.5_f32, track_color)
        } else if hover_t > 0.001 {
            Stroke::new(1.0_f32, theme.grid_line_bar_c32())
        } else {
            Stroke::new(1.0_f32, theme.grid_line_sub_c32().gamma_multiply(0.45))
        };
        painter.with_clip_rect(header.intersect(area)).rect_stroke(
            header_inner,
            Rounding::same(6.0),
            card_stroke,
        );

        // Tarja colorida de identificação da faixa à esquerda
        let stripe_rect =
            Rect::from_min_size(header_inner.min, Vec2::new(4.0, header_inner.height()));
        painter.with_clip_rect(header.intersect(area)).rect_filled(
            stripe_rect,
            Rounding {
                nw: 6.0,
                sw: 6.0,
                ne: 0.0,
                se: 0.0,
            },
            track_color,
        );

        let content_rect = Rect::from_min_max(
            header_inner.min + Vec2::new(6.5, 3.0),
            header_inner.max - Vec2::new(4.0, 3.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("track_header", i))
                .max_rect(content_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(content_rect.intersect(area));
        let rename_id = ui.id().with(("rename", i));
        let renaming = ui
            .ctx()
            .data_mut(|d| d.get_temp::<bool>(rename_id).unwrap_or(false));

        // Linha 1: Avatar do Cantor + Badge #N + Nome da Faixa
        child.horizontal(|ui| {
            let avatar_size = 18.0f32;
            let (avatar_rect, avatar_resp) =
                ui.allocate_exact_size(Vec2::splat(avatar_size), egui::Sense::click());
            if avatar_resp.clicked() {
                *active = i;
            }
            let avatar_center = avatar_rect.center();
            let avatar_radius = avatar_size * 0.5;

            ui.painter().circle_filled(
                avatar_center,
                avatar_radius,
                if is_selected {
                    track_color.gamma_multiply(0.85)
                } else {
                    theme.bg_canvas_c32()
                },
            );
            let initial = if tracks[i].singer.is_empty() {
                "🎤".to_string()
            } else {
                tracks[i]
                    .singer
                    .chars()
                    .next()
                    .unwrap_or('🎤')
                    .to_uppercase()
                    .to_string()
            };
            ui.painter().text(
                avatar_center,
                egui::Align2::CENTER_CENTER,
                initial,
                egui::FontId::proportional(9.0),
                if is_selected {
                    Color32::WHITE
                } else {
                    theme.text_primary_c32()
                },
            );
            ui.painter().circle_stroke(
                avatar_center,
                avatar_radius,
                Stroke::new(
                    1.0_f32,
                    if avatar_resp.hovered() {
                        Color32::WHITE
                    } else {
                        track_color
                    },
                ),
            );

            let badge_bg = if is_selected {
                track_color.gamma_multiply(0.35)
            } else {
                theme.bg_canvas_c32()
            };
            let (num_rect, num_resp) =
                ui.allocate_exact_size(Vec2::new(18.0, 15.0), egui::Sense::click());
            if num_resp.clicked() {
                *active = i;
            }
            ui.painter()
                .rect_filled(num_rect, Rounding::same(3.0), badge_bg);
            ui.painter().text(
                num_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("#{}", i + 1),
                egui::FontId::monospace(8.5),
                if is_selected {
                    Color32::WHITE
                } else {
                    theme.text_muted_c32()
                },
            );

            if renaming {
                let mut name_buf = tracks[i].name.clone();
                let r = ui.add_sized(
                    [ui.available_width(), 16.0],
                    egui::TextEdit::singleline(&mut name_buf),
                );
                if r.changed() {
                    tracks[i].name = name_buf;
                    changed = true;
                }
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                if r.lost_focus() {
                    ui.ctx().data_mut(|d| d.insert_temp(rename_id, false));
                }
            } else {
                let r = ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(&tracks[i].name)
                                .strong()
                                .size(11.0)
                                .color(if is_selected {
                                    Color32::WHITE
                                } else {
                                    theme.text_primary_c32()
                                }),
                        )
                        .truncate()
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_text(&tracks[i].name);
                if r.clicked() {
                    *active = i;
                }
                if r.double_clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(rename_id, true));
                }
                r.context_menu(|ui| {
                    ui.label(
                        RichText::new(&tracks[i].name)
                            .strong()
                            .color(theme.text_primary_c32()),
                    );
                    ui.separator();
                    if ui
                        .button(lang.tr("Renomear faixa", "Rename track"))
                        .clicked()
                    {
                        ui.ctx().data_mut(|d| d.insert_temp(rename_id, true));
                        ui.close_menu();
                    }
                    if !available_singers.is_empty() {
                        ui.menu_button(lang.tr("Mudar cantor", "Change singer"), |ui| {
                            for s in available_singers {
                                let is_curr = tracks[i].singer == s.name;
                                let label = if !s.author.is_empty() {
                                    format!("{} ({})", s.name, s.author)
                                } else {
                                    s.name.clone()
                                };
                                if ui.selectable_label(is_curr, label).clicked() {
                                    *active = i;
                                    tracks[i].singer = s.name.clone();
                                    tracks[i].voicebank_path = Some(s.path.display().to_string());
                                    *singer_to_activate =
                                        Some((i, s.name.clone(), Some(s.path.clone())));
                                    changed = true;
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                    ui.menu_button(lang.tr("Cor da faixa", "Track color"), |ui| {
                        let mut color_buf = tracks[i].color_rgb;
                        if draw_color_palette(ui, &mut color_buf, lang) {
                            tracks[i].color_rgb = color_buf;
                            changed = true;
                            ui.close_menu();
                        }
                    });
                    ui.separator();
                    if ui
                        .button(lang.tr("Nova parte vocal (30s)", "New vocal part (30s)"))
                        .clicked()
                    {
                        new_part = Some((i, 30_000.0));
                        ui.close_menu();
                    }
                    if ui
                        .button(lang.tr("Duplicar faixa", "Duplicate track"))
                        .clicked()
                    {
                        duplicate_track = Some(i);
                        ui.close_menu();
                    }
                    if track_count > 1
                        && ui
                            .button(lang.tr("Excluir faixa", "Delete track"))
                            .clicked()
                    {
                        delete_track = Some(i);
                        ui.close_menu();
                    }
                });
            }
        });

        // Linha 2: Cantor / Voicebank com Seletor Rápido
        child.horizontal(|ui| {
            let singer_label = if tracks[i].singer.is_empty() {
                lang.tr("Sem cantor ▾", "No singer ▾").to_string()
            } else {
                format!("🎤 {} ▾", tracks[i].singer)
            };
            let mb = ui.menu_button(
                egui::RichText::new(singer_label)
                    .size(9.5)
                    .color(if tracks[i].singer.is_empty() {
                        theme.text_muted_c32()
                    } else {
                        theme.text_primary_c32()
                    }),
                |ui| {
                    ui.set_min_width(240.0);
                    ui.label(
                        egui::RichText::new(lang.tr("Selecionar Cantor", "Select Singer"))
                            .strong()
                            .size(11.0),
                    );
                    ui.separator();
                    let search_id = ui.id().with(("singer_search", i));
                    let mut search = ui
                        .ctx()
                        .data_mut(|d| d.get_temp::<String>(search_id).unwrap_or_default());
                    ui.add(
                        egui::TextEdit::singleline(&mut search)
                            .hint_text(lang.tr("Buscar...", "Search...")),
                    );
                    let query = search.to_lowercase();
                    ui.ctx().data_mut(|d| d.insert_temp(search_id, search));

                    egui::ScrollArea::vertical()
                        .max_height(200.0)
                        .show(ui, |ui| {
                            for s in available_singers {
                                if !query.is_empty()
                                    && !s.name.to_lowercase().contains(&query)
                                    && !s.author.to_lowercase().contains(&query)
                                {
                                    continue;
                                }
                                let is_curr = tracks[i].singer == s.name;
                                let label_text = if !s.author.is_empty() {
                                    format!("{} ({})", s.name, s.author)
                                } else if !s.voice_type.is_empty() {
                                    format!("{} [{}]", s.name, s.voice_type)
                                } else {
                                    s.name.clone()
                                };
                                if ui.selectable_label(is_curr, label_text).clicked() {
                                    *active = i;
                                    tracks[i].singer = s.name.clone();
                                    tracks[i].voicebank_path = Some(s.path.display().to_string());
                                    *singer_to_activate =
                                        Some((i, s.name.clone(), Some(s.path.clone())));
                                    changed = true;
                                    ui.close_menu();
                                }
                            }
                        });
                },
            );
            if mb.response.clicked() {
                *active = i;
            }
        });

        // Linha 3: Controles rápidos (M, S, FX, Reorder)
        child.horizontal(|ui| {
            // Mute
            let (m_rect, m_resp) =
                ui.allocate_exact_size(Vec2::new(18.0, 15.0), egui::Sense::click());
            if m_resp.clicked() {
                tracks[i].mute = !tracks[i].mute;
                changed = true;
            }
            let (m_bg, m_fg) = if tracks[i].mute {
                (Color32::from_rgb(215, 55, 55), Color32::WHITE)
            } else {
                (theme.bg_canvas_c32(), theme.text_muted_c32())
            };
            ui.painter().rect_filled(m_rect, Rounding::same(3.0), m_bg);
            ui.painter().text(
                m_rect.center(),
                egui::Align2::CENTER_CENTER,
                "M",
                egui::FontId::proportional(9.0),
                m_fg,
            );

            // Solo
            let (s_rect, s_resp) =
                ui.allocate_exact_size(Vec2::new(18.0, 15.0), egui::Sense::click());
            if s_resp.clicked() {
                tracks[i].solo = !tracks[i].solo;
                changed = true;
            }
            let (s_bg, s_fg) = if tracks[i].solo {
                (
                    Color32::from_rgb(235, 185, 45),
                    Color32::from_rgb(20, 20, 20),
                )
            } else {
                (theme.bg_canvas_c32(), theme.text_muted_c32())
            };
            ui.painter().rect_filled(s_rect, Rounding::same(3.0), s_bg);
            ui.painter().text(
                s_rect.center(),
                egui::Align2::CENTER_CENTER,
                "S",
                egui::FontId::proportional(9.0),
                s_fg,
            );

            let has_fx = tracks[i].fx_rack.is_some();
            let (fx_bg, fx_fg) = if has_fx {
                (Color32::from_rgb(60, 140, 215), Color32::WHITE)
            } else {
                (theme.bg_canvas_c32(), theme.text_muted_c32())
            };
            let (fx_rect, fx_resp) =
                ui.allocate_exact_size(Vec2::new(22.0, 15.0), egui::Sense::click());
            ui.painter()
                .rect_filled(fx_rect, Rounding::same(3.0), fx_bg);
            ui.painter().rect_stroke(
                fx_rect,
                Rounding::same(3.0),
                Stroke::new(0.5_f32, theme.grid_line_sub_c32()),
            );
            ui.painter().text(
                fx_rect.center(),
                egui::Align2::CENTER_CENTER,
                "FX",
                egui::FontId::proportional(8.5),
                fx_fg,
            );
            if fx_resp.clicked() {
                fx.target_track = Some(i);
                fx.is_open = true;
            }

            let r = ui
                .add(
                    egui::Label::new(RichText::new("⠿").size(11.0).color(theme.text_muted_c32()))
                        .sense(egui::Sense::drag()),
                )
                .on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text(lang.tr("Arrastar para reordenar", "Drag to reorder"));
            if r.drag_started() {
                *drag = Some(i);
            }
        });
        let edge = Rect::from_min_max(
            Pos2::new(header.right() - 4.0, area.top()),
            Pos2::new(header.right() + 4.0, timeline.bottom()),
        );
        let resize = ui
            .interact(
                edge.intersect(area),
                ui.id().with(("resize_track", i)),
                egui::Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
            .on_hover_text(lang.tr(
                "Arraste para ajustar a largura da faixa (duplo clique para redefinir)",
                "Drag to resize track (double-click to reset)",
            ));
        let is_edge_active = resize.hovered() || resize.dragged();
        let edge_stroke = if is_edge_active {
            Stroke::new(2.0_f32, theme.accent_c32())
        } else {
            Stroke::new(1.0_f32, theme.grid_line_sub_c32())
        };
        painter.line_segment(
            [
                Pos2::new(header.right(), area.top()),
                Pos2::new(header.right(), timeline.bottom()),
            ],
            edge_stroke,
        );
        if resize.double_clicked() {
            widths[i] = default_width;
            ui.ctx().request_repaint();
        } else if resize.dragged() {
            widths[i] = (width + resize.drag_delta().x).clamp(48.0, 600.0);
            ui.ctx().request_repaint();
        }
        if let Some(from) = *drag {
            if from != i {
                let hover_pos = ui
                    .input(|inp| inp.pointer.hover_pos())
                    .unwrap_or(Pos2::ZERO);
                if header.contains(hover_pos) {
                    painter.with_clip_rect(header.intersect(area)).rect_filled(
                        header_inner,
                        Rounding::same(4.0),
                        theme.accent_c32().gamma_multiply(0.25),
                    );
                    let insert_x = if hover_pos.x < header.center().x {
                        header.left()
                    } else {
                        header.right()
                    };
                    painter.with_clip_rect(area).line_segment(
                        [
                            Pos2::new(insert_x, area.top()),
                            Pos2::new(insert_x, timeline.bottom()),
                        ],
                        Stroke::new(3.0_f32, theme.accent_c32()),
                    );
                }
            }
        }
        if ui.input(|inp| inp.pointer.any_released()) {
            if let Some(hover_pos) = ui.input(|inp| inp.pointer.hover_pos()) {
                if header.contains(hover_pos) {
                    if let Some(from) = drag.take() {
                        let to = if hover_pos.x < header.center().x {
                            if from < i {
                                i.saturating_sub(1)
                            } else {
                                i
                            }
                        } else {
                            if from > i {
                                (i + 1).min(track_count.saturating_sub(1))
                            } else {
                                i
                            }
                        };
                        if from != to {
                            reorder = Some((from, to));
                        }
                    }
                }
            }
        }
        painter.with_clip_rect(timeline).line_segment(
            [
                Pos2::new(x, timeline.top()),
                Pos2::new(x, timeline.bottom()),
            ],
            Stroke::new(1.0_f32, theme.grid_line_sub_c32()),
        );
    }
    if let Some(from) = *drag {
        if let Some(mpos) = ui.input(|inp| inp.pointer.hover_pos()) {
            let ghost_rect =
                Rect::from_center_size(mpos + Vec2::new(0.0, -20.0), Vec2::new(120.0, 26.0));
            painter.rect_filled(
                ghost_rect,
                Rounding::same(4.0),
                theme.card_bg_c32().linear_multiply(1.3),
            );
            painter.rect_stroke(
                ghost_rect,
                Rounding::same(4.0),
                Stroke::new(1.5_f32, theme.accent_c32()),
            );
            let tname = tracks
                .get(from)
                .map(|t| t.name.as_str())
                .unwrap_or(lang.tr("Faixa", "Track"));
            painter.text(
                ghost_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("⠿ {}", tname),
                egui::FontId::proportional(11.0),
                theme.text_primary_c32(),
            );
        }
    }
    let mut delete_voice = None;
    let mut duplicate_voice = None;
    let mut split_voice = None;
    for i in 0..parts.len() {
        let part_track_index = parts[i].track_index;
        let part_position_ms = parts[i].position_ms;
        let width = widths
            .get(part_track_index)
            .copied()
            .unwrap_or(default_width);
        let duration = parts[i].effective_duration_ms();
        let rect = Rect::from_min_size(
            Pos2::new(
                timeline.left() + offsets.get(part_track_index).copied().unwrap_or(0.0) - *scroll_x
                    + 3.0,
                timeline.top() + part_position_ms as f32 * *zoom - *scroll_y,
            ),
            Vec2::new(width - 6.0, (duration as f32 * *zoom).max(18.0)),
        );
        if !rect.intersects(timeline) {
            continue;
        }

        let p = painter.with_clip_rect(timeline);
        let track_color = tracks
            .get(part_track_index)
            .map(|t| track_color(t, part_track_index, theme))
            .unwrap_or_else(|| track_accent_color(part_track_index, theme));
        let is_part_selected = *active == part_track_index;
        let clip_bg = if is_part_selected {
            track_color.gamma_multiply(0.28)
        } else {
            track_color.gamma_multiply(0.18)
        };
        p.rect_filled(rect, Rounding::same(6.0), clip_bg);
        p.rect_stroke(
            rect,
            Rounding::same(6.0),
            Stroke::new(
                if is_part_selected { 1.5_f32 } else { 1.0_f32 },
                if is_part_selected {
                    track_color
                } else {
                    track_color.gamma_multiply(0.45)
                },
            ),
        );

        // Cabeçalho do clipe vocal com nome e duração
        let clip_hdr_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 17.0));
        p.rect_filled(
            clip_hdr_rect,
            Rounding {
                nw: 6.0,
                ne: 6.0,
                sw: 0.0,
                se: 0.0,
            },
            track_color.gamma_multiply(0.60),
        );
        let title_label = format!("🎵 {}", parts[i].name);
        p.text(
            Pos2::new(clip_hdr_rect.left() + 5.0, clip_hdr_rect.center().y),
            egui::Align2::LEFT_CENTER,
            title_label,
            egui::FontId::proportional(9.0),
            Color32::WHITE,
        );
        let dur_str = format_time_sec_min(duration);
        let dur_w = dur_str.len() as f32 * 5.5 + 8.0;
        let dur_rect = Rect::from_min_size(
            Pos2::new(
                clip_hdr_rect.right() - dur_w - 3.0,
                clip_hdr_rect.center().y - 6.0,
            ),
            Vec2::new(dur_w, 12.0),
        );
        p.rect_filled(dur_rect, Rounding::same(3.0), Color32::from_black_alpha(70));
        p.text(
            dur_rect.center(),
            egui::Align2::CENTER_CENTER,
            dur_str,
            egui::FontId::monospace(8.0),
            Color32::from_white_alpha(220),
        );

        // Mini piano roll com mini notas em blocos arredondados
        let note_w = (rect.width() / 42.0).clamp(3.5, 7.0);
        for n in &parts[i].notes {
            let nx =
                rect.left() + 6.0 + (n.midi_key() as f32 / 127.0) * (rect.width() - 12.0).max(1.0);
            let y = rect.top() + 18.0 + n.position_ms as f32 * *zoom;
            let note_len = (n.duration_ms as f32 * *zoom).max(3.0);
            let note_rect =
                Rect::from_min_size(Pos2::new(nx - note_w * 0.5, y), Vec2::new(note_w, note_len));
            p.rect_filled(
                note_rect,
                Rounding::same(1.5),
                Color32::from_rgb(252, 250, 246),
            );
        }

        // Alça inferior de redimensionamento de duração (bottom 8px)
        let bottom_handle_rect =
            Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 8.0), rect.max);
        let bottom_resp = ui
            .interact(
                bottom_handle_rect.intersect(timeline),
                ui.id().with(("voice_resize", i)),
                egui::Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text(lang.tr(
                "Arraste para redimensionar duração (duplo clique para ajustar às notas)",
                "Drag to resize duration (double-click to fit to notes)",
            ));

        let grip_w = (rect.width() * 0.35).clamp(14.0, 48.0);
        let grip_rect = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.bottom() - 4.0),
            Vec2::new(grip_w, 3.0),
        );
        let grip_color = if bottom_resp.hovered() || bottom_resp.dragged() {
            theme.accent_c32()
        } else {
            track_color.gamma_multiply(0.85)
        };
        p.rect_filled(grip_rect, Rounding::same(1.5), grip_color);

        if bottom_resp.double_clicked() {
            parts[i].duration_ms = 0.0;
            changed = true;
        } else if bottom_resp.dragged() {
            let delta_y = bottom_resp.drag_delta().y;
            let delta_ms = delta_y as f64 / *zoom as f64;
            let notes_end = parts[i]
                .notes
                .iter()
                .map(|n| n.position_ms + n.duration_ms)
                .fold(500.0, f64::max);
            parts[i].duration_ms = (parts[i].effective_duration_ms() + delta_ms)
                .max(notes_end)
                .max(500.0);
            changed = true;
        }

        // Corpo do clipe (área acima da alça inferior)
        let body_rect = Rect::from_min_max(
            rect.min,
            Pos2::new(rect.right(), (rect.bottom() - 8.0).max(rect.top())),
        );
        let r = ui.interact(
            body_rect.intersect(timeline),
            ui.id().with(("voice", i)),
            egui::Sense::click_and_drag(),
        );

        if r.clicked() {
            *active = parts[i].track_index;
            *active_part_index = Some(i);
        }
        let acc_id = ui.id().with(("voice_drag_accum", i));
        if r.drag_started() {
            ui.ctx()
                .data_mut(|d| d.insert_temp(acc_id, parts[i].position_ms));
        }
        if r.dragged() {
            let mut accum = ui
                .ctx()
                .data_mut(|d| d.get_temp::<f64>(acc_id))
                .unwrap_or(parts[i].position_ms);
            let delta_ms = ui.input(|inp| inp.pointer.delta().y) as f64 / (*zoom).max(0.001) as f64;
            accum = (accum + delta_ms).max(0.0);
            ui.ctx().data_mut(|d| d.insert_temp(acc_id, accum));

            let snap_ms = 60000.0 / bpm.max(1.0) * 0.5; // colcheia (1/8)
            let bypass_snap = ui.input(|inp| inp.modifiers.shift || inp.modifiers.alt);
            parts[i].position_ms = if !bypass_snap && snap_ms > 0.0 {
                ((accum / snap_ms).round() * snap_ms).max(0.0)
            } else {
                accum
            };
            changed = true;
        }
        if r.drag_stopped() {
            ui.ctx().data_mut(|d| {
                d.remove_temp::<f64>(acc_id);
            });
        }
        r.context_menu(|ui| {
            ui.label(
                RichText::new(&parts[i].name)
                    .strong()
                    .color(theme.text_primary_c32()),
            );
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(lang.tr("Nome:", "Name:"));
                let mut part_name_buf = parts[i].name.clone();
                if ui.text_edit_singleline(&mut part_name_buf).changed() {
                    parts[i].name = part_name_buf;
                    changed = true;
                }
            });
            ui.menu_button(lang.tr("Duração da parte", "Part duration"), |ui| {
                if ui
                    .button(lang.tr("Ajustar às notas (Auto)", "Fit to notes (Auto)"))
                    .clicked()
                {
                    parts[i].duration_ms = 0.0;
                    changed = true;
                    ui.close_menu();
                }
                for (label, dur_ms) in [
                    (lang.tr("5 segundos", "5 seconds"), 5_000.0),
                    (lang.tr("10 segundos", "10 seconds"), 10_000.0),
                    (lang.tr("30 segundos", "30 seconds"), 30_000.0),
                    (lang.tr("1 minuto", "1 minute"), 60_000.0),
                    (lang.tr("2 minutos", "2 minutes"), 120_000.0),
                    (lang.tr("5 minutos", "5 minutes"), 300_000.0),
                ] {
                    let is_sel = (parts[i].effective_duration_ms() - dur_ms).abs() < 50.0;
                    if ui.selectable_label(is_sel, label).clicked() {
                        parts[i].duration_ms = dur_ms;
                        changed = true;
                        ui.close_menu();
                    }
                }
            });
            if tracks.len() > 1 {
                ui.menu_button(lang.tr("Mover para faixa", "Move to track"), |ui| {
                    for (t_idx, t) in tracks.iter().enumerate() {
                        let is_current = t_idx == parts[i].track_index;
                        if ui
                            .selectable_label(is_current, format!("{}: {}", t_idx + 1, t.name))
                            .clicked()
                        {
                            parts[i].track_index = t_idx;
                            changed = true;
                            ui.close_menu();
                        }
                    }
                });
            }
            if !available_singers.is_empty() {
                ui.menu_button(
                    lang.tr("Mudar cantor da faixa", "Change track singer"),
                    |ui| {
                        let t_idx = parts[i].track_index;
                        if let Some(t) = tracks.get(t_idx) {
                            let cur_singer = t.singer.clone();
                            for s in available_singers {
                                let is_curr = cur_singer == s.name;
                                let label = if !s.author.is_empty() {
                                    format!("{} ({})", s.name, s.author)
                                } else {
                                    s.name.clone()
                                };
                                if ui.selectable_label(is_curr, label).clicked() {
                                    *active = t_idx;
                                    if let Some(track) = tracks.get_mut(t_idx) {
                                        track.singer = s.name.clone();
                                        track.voicebank_path = Some(s.path.display().to_string());
                                    }
                                    *singer_to_activate =
                                        Some((t_idx, s.name.clone(), Some(s.path.clone())));
                                    changed = true;
                                    ui.close_menu();
                                }
                            }
                        }
                    },
                );
            }
            ui.menu_button(lang.tr("Cor da faixa", "Track color"), |ui| {
                let t_idx = parts[i].track_index;
                if let Some(t) = tracks.get(t_idx) {
                    let mut color_buf = t.color_rgb;
                    if draw_color_palette(ui, &mut color_buf, lang) {
                        if let Some(track) = tracks.get_mut(t_idx) {
                            track.color_rgb = color_buf;
                        }
                        changed = true;
                        ui.close_menu();
                    }
                }
            });
            ui.separator();
            if ui.button(lang.tr("Duplicar", "Duplicate")).clicked() {
                duplicate_voice = Some(i);
                ui.close_menu();
            }
            if ui
                .button(lang.tr("Dividir no cursor", "Split at playhead"))
                .clicked()
            {
                split_voice = Some(i);
                ui.close_menu();
            }
            if ui.button(lang.tr("Excluir", "Delete")).clicked() {
                delete_voice = Some(i);
                ui.close_menu();
            }
        });
    }
    if let Some(i) = duplicate_voice {
        let mut p = parts[i].clone();
        p.position_ms += p.effective_duration_ms();
        parts.push(p);
        changed = true;
    }
    if let Some(i) = split_voice {
        let rel = *playhead - parts[i].position_ms;
        let old_dur = parts[i].effective_duration_ms();
        if rel > 0.0 && rel < old_dur {
            let mut right = parts[i].clone();
            right.position_ms = *playhead;
            right.duration_ms = (old_dur - rel).max(500.0);
            parts[i].duration_ms = rel.max(500.0);
            right.notes.clear();
            parts[i].notes.retain_mut(|n| {
                if n.position_ms >= rel {
                    let mut n = n.clone();
                    n.position_ms -= rel;
                    right.notes.push(n);
                    false
                } else {
                    true
                }
            });
            parts.push(right);
            changed = true;
        }
    }
    let mut delete_wave = None;
    let mut duplicate_wave = None;
    let mut split_wave = None;
    for i in 0..waves.len() {
        let w_track_index = waves[i].track_index;
        let w_position_ms = waves[i].position_ms;
        let w_duration_ms = waves[i].duration_ms;
        let w_file_offset_ms = waves[i].file_offset_ms;
        let width = widths.get(w_track_index).copied().unwrap_or(default_width);
        let rect = Rect::from_min_size(
            Pos2::new(
                timeline.left() + offsets.get(w_track_index).copied().unwrap_or(0.0) - *scroll_x
                    + 3.0,
                timeline.top() + w_position_ms as f32 * *zoom - *scroll_y,
            ),
            Vec2::new(width - 6.0, (w_duration_ms as f32 * *zoom).max(8.0)),
        );
        if !rect.intersects(timeline) {
            continue;
        }
        let r = ui.interact(
            rect.intersect(timeline),
            ui.id().with(("wave", i)),
            egui::Sense::click_and_drag(),
        );
        let p = painter.with_clip_rect(timeline);
        let track_color = tracks
            .get(w_track_index)
            .map(|t| track_color(t, w_track_index, theme))
            .unwrap_or_else(|| track_accent_color(w_track_index, theme));
        p.rect_filled(rect, Rounding::same(6.0), track_color.gamma_multiply(0.22));
        p.rect_stroke(
            rect,
            Rounding::same(6.0),
            Stroke::new(1.0_f32, track_color.gamma_multiply(0.55)),
        );
        let clip_hdr_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 17.0));
        p.rect_filled(
            clip_hdr_rect,
            Rounding {
                nw: 6.0,
                ne: 6.0,
                sw: 0.0,
                se: 0.0,
            },
            track_color.gamma_multiply(0.48),
        );
        p.text(
            Pos2::new(clip_hdr_rect.left() + 5.0, clip_hdr_rect.center().y),
            egui::Align2::LEFT_CENTER,
            format!("🌊 {}", waves[i].name),
            egui::FontId::proportional(9.0),
            Color32::WHITE,
        );
        let wave_dur_str = format_time_sec_min(w_duration_ms);
        let dur_w = wave_dur_str.len() as f32 * 5.5 + 8.0;
        let dur_rect = Rect::from_min_size(
            Pos2::new(
                clip_hdr_rect.right() - dur_w - 3.0,
                clip_hdr_rect.center().y - 6.0,
            ),
            Vec2::new(dur_w, 12.0),
        );
        p.rect_filled(dur_rect, Rounding::same(3.0), Color32::from_black_alpha(70));
        p.text(
            dur_rect.center(),
            egui::Align2::CENTER_CENTER,
            wave_dur_str,
            egui::FontId::monospace(8.0),
            Color32::from_white_alpha(220),
        );
        if let Some(preview) = cached_waveform(&waves[i].file_path) {
            for y in (timeline.top() - rect.top()).max(0.0) as usize
                ..rect.height().min(timeline.bottom() - rect.top()).max(0.0) as usize
            {
                let source_ms = w_file_offset_ms + y as f64 / *zoom as f64;
                if let Some((lo, hi)) = preview.peaks.get((source_ms / preview.bucket_ms) as usize)
                {
                    p.line_segment(
                        [
                            Pos2::new(
                                rect.center().x + lo * rect.width() * 0.45,
                                rect.top() + y as f32,
                            ),
                            Pos2::new(
                                rect.center().x + hi * rect.width() * 0.45,
                                rect.top() + y as f32,
                            ),
                        ],
                        Stroke::new(1.0_f32, theme.text_primary_c32()),
                    );
                }
            }
        } else {
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                lang.tr("Waveform indisponível", "Waveform unavailable"),
                egui::FontId::proportional(10.0),
                theme.text_muted_c32(),
            );
        }
        if r.clicked() {
            *active = w_track_index;
        }
        let acc_id = ui.id().with(("wave_drag_accum", i));
        if r.drag_started() {
            ui.ctx().data_mut(|d| d.insert_temp(acc_id, w_position_ms));
        }
        if r.dragged() {
            let mut accum = ui
                .ctx()
                .data_mut(|d| d.get_temp::<f64>(acc_id))
                .unwrap_or(w_position_ms);
            let delta_ms = ui.input(|i| i.pointer.delta().y) as f64 / (*zoom).max(0.001) as f64;
            accum = (accum + delta_ms).max(0.0);
            ui.ctx().data_mut(|d| d.insert_temp(acc_id, accum));

            let snap_ms = 60000.0 / bpm.max(1.0) * 0.5;
            let bypass_snap = ui.input(|i| i.modifiers.shift || i.modifiers.alt);
            waves[i].position_ms = if !bypass_snap && snap_ms > 0.0 {
                ((accum / snap_ms).round() * snap_ms).max(0.0)
            } else {
                accum
            };
            changed = true;
        }
        if r.drag_stopped() {
            ui.ctx().data_mut(|d| {
                d.remove_temp::<f64>(acc_id);
            });
        }
        r.context_menu(|ui| {
            if ui.button(lang.tr("Duplicar", "Duplicate")).clicked() {
                duplicate_wave = Some(i);
                ui.close_menu();
            }
            if ui
                .button(lang.tr("Dividir no cursor", "Split at playhead"))
                .clicked()
            {
                split_wave = Some(i);
                ui.close_menu();
            }
            if ui.button(lang.tr("Excluir", "Delete")).clicked() {
                delete_wave = Some(i);
                ui.close_menu();
            }
        });
    }
    if let Some(i) = duplicate_wave {
        let mut w = waves[i].clone();
        w.position_ms += w.duration_ms;
        waves.push(w);
        changed = true;
    }
    if let Some(i) = split_wave {
        let rel = *playhead - waves[i].position_ms;
        if rel > 0.0 && rel < waves[i].duration_ms {
            let mut w = waves[i].clone();
            w.position_ms = *playhead;
            w.file_offset_ms += rel;
            w.duration_ms -= rel;
            waves[i].duration_ms = rel;
            waves.push(w);
            changed = true;
        }
    }
    if let Some(i) = delete_wave {
        waves.remove(i);
        changed = true;
    }
    if show_track_mixer {
        let (splitter_rect, splitter) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 7.0),
            egui::Sense::click_and_drag(),
        );
        let splitter = splitter
            .on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text(lang.tr(
                "Arraste para ajustar o tamanho da timeline e controles da faixa (duplo clique para redefinir)",
                "Drag to resize timeline vs track controls (double-click to reset)",
            ));
        let splitter_hover = splitter.hovered() || splitter.dragged();
        ui.painter().rect_filled(
            splitter_rect,
            1.0,
            if splitter_hover {
                theme.accent_c32().gamma_multiply(0.35)
            } else {
                theme.grid_line_sub_c32().gamma_multiply(0.30)
            },
        );
        ui.painter().line_segment(
            [
                Pos2::new(splitter_rect.center().x - 20.0, splitter_rect.center().y),
                Pos2::new(splitter_rect.center().x + 20.0, splitter_rect.center().y),
            ],
            Stroke::new(
                1.5_f32,
                if splitter_hover {
                    theme.accent_c32()
                } else {
                    theme.text_muted_c32()
                },
            ),
        );
        if splitter.double_clicked() {
            timeline_ratio = 0.55;
            ui.ctx()
                .data_mut(|d| d.insert_persisted(timeline_height_ratio_id, timeline_ratio));
            ui.ctx().request_repaint();
        } else if splitter.dragged() {
            let delta_y = splitter.drag_delta().y;
            let total_avail = (available_h - 78.0).max(100.0);
            let cur_h = height + delta_y;
            timeline_ratio = (cur_h / total_avail).clamp(0.15, 0.85);
            ui.ctx()
                .data_mut(|d| d.insert_persisted(timeline_height_ratio_id, timeline_ratio));
            ui.ctx().request_repaint();
        }
        egui::ScrollArea::vertical()
            .id_salt("arrangement_lower_controls")
            .max_height(lower_height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let (controls_area, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 166.0),
                    egui::Sense::hover(),
                );
                let any_solo = tracks.iter().any(|track| track.solo);
                for i in 0..tracks.len() {
                    let width = widths[i];
                    let x = timeline.left() + offsets[i] - *scroll_x;
                    if x + width < timeline.left() || x > area.right() {
                        continue;
                    }
                    let controls = Rect::from_min_size(
                        Pos2::new(x, controls_area.top()),
                        Vec2::new(width, 166.0),
                    );
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("track_controls", i))
                            .max_rect(controls)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    child
                        .set_clip_rect(controls.intersect(controls_area).intersect(ui.clip_rect()));
                    child.spacing_mut().slider_width = width - 16.0;
                    child.horizontal(|ui| {
                        let mut mute = tracks[i].mute;
                        if draw_track_mute_btn(ui, &mut mute, theme) {
                            tracks[i].mute = mute;
                            changed = true;
                        }
                        let mut solo = tracks[i].solo;
                        if draw_track_solo_btn(ui, &mut solo, theme) {
                            tracks[i].solo = solo;
                            changed = true;
                        }
                    });
                    if let Some(bus_action) = draw_track_bus_and_automation_controls(
                        &mut child, &tracks[i], i, *playhead, theme, lang,
                    ) {
                        apply_track_bus_auto_action(&mut tracks[i], bus_action);
                        changed = true;
                    }
                    child.add_space(2.0);
                    let mut vol_db = tracks[i].volume_db;
                    child.horizontal(|ui| {
                        ui.label(
                            RichText::new(lang.tr("VOL", "VOL"))
                                .size(9.0)
                                .color(theme.text_muted_c32()),
                        );
                        let vol_str = if vol_db <= -59.0 {
                            "-∞ dB".to_string()
                        } else {
                            format!("{:+.1} dB", vol_db)
                                .replace('-', "−")
                                .replace('.', ",")
                        };
                        ui.label(
                            RichText::new(vol_str)
                                .size(9.0)
                                .monospace()
                                .color(theme.text_primary_c32()),
                        );
                    });
                    if child
                        .add(egui::Slider::new(&mut vol_db, -60.0..=12.0).show_value(false))
                        .on_hover_text(format!("{:.1} dB", vol_db))
                        .changed()
                    {
                        tracks[i].volume_db = vol_db;
                        changed = true;
                    }

                    let mut pan_val = tracks[i].pan;
                    child.horizontal(|ui| {
                        ui.label(
                            RichText::new(lang.tr("PAN", "PAN"))
                                .size(9.0)
                                .color(theme.text_muted_c32()),
                        );
                        let pan_str = if pan_val.abs() < 0.03 {
                            "C".to_string()
                        } else if pan_val < 0.0 {
                            format!("L{:.0}%", -pan_val * 100.0)
                        } else {
                            format!("R{:.0}%", pan_val * 100.0)
                        };
                        ui.label(
                            RichText::new(pan_str)
                                .size(9.0)
                                .monospace()
                                .color(theme.text_primary_c32()),
                        );
                    });
                    if child
                        .add(egui::Slider::new(&mut pan_val, -1.0..=1.0).show_value(false))
                        .on_hover_text(format!("Pan {:.2}", pan_val))
                        .changed()
                    {
                        tracks[i].pan = pan_val;
                        changed = true;
                    }

                    let audible = !tracks[i].mute && (!any_solo || tracks[i].solo);
                    let pan = tracks[i].pan.clamp(-1.0, 1.0) as f32;
                    let pan_gain = if pan < 0.0 {
                        (1.0 + pan).sqrt()
                    } else {
                        (1.0 - pan).sqrt()
                    };
                    let level = if audible {
                        waves
                            .iter()
                            .filter(|w| w.track_index == i)
                            .filter_map(|w| audio_part_level(w, &tracks[i], *playhead))
                            .fold(0.0, f32::max)
                            * pan_gain
                    } else {
                        0.0
                    };
                    let meter = &mut meters[i];
                    if playing {
                        meter.level = meter.level.max(level);
                        meter.peak = meter.peak.max(meter.level);
                    }
                    let level = if playing { meter.level } else { 0.0 };
                    child.label(
                        RichText::new(lang.tr("NÍVEL", "LEVEL"))
                            .size(9.0)
                            .color(theme.text_muted_c32()),
                    );
                    draw_vu_meter_led(&mut child, level, meter.peak, width - 12.0, theme);
                }
                egui::CollapsingHeader::new(lang.tr("EQ global", "Global EQ"))
                    .default_open(true)
                    .show(ui, |ui| {
                        changed |= draw_eq_with_lang(ui, theme, master, lang);
                    });
            });
    }
    if let Some(i) = duplicate_track {
        let target = tracks.len();
        tracks.push(tracks[i].clone());
        widths.push(widths[i]);
        let vp: Vec<_> = parts
            .iter()
            .filter(|p| p.track_index == i)
            .cloned()
            .map(|mut p| {
                p.track_index = target;
                p
            })
            .collect();
        parts.extend(vp);
        let wp: Vec<_> = waves
            .iter()
            .filter(|p| p.track_index == i)
            .cloned()
            .map(|mut p| {
                p.track_index = target;
                p
            })
            .collect();
        waves.extend(wp);
        changed = true;
    }
    if delete_track.is_none() {
        if let Some((from, to)) = reorder {
            if move_track_and_remap_parts(tracks, parts, waves, meters, active, from, to) {
                let width = widths.remove(from);
                widths.insert(to, width);
                changed = true;
            }
        }
    }
    if ui.input(|i| i.pointer.any_released()) {
        *drag = None;
    }
    let y = timeline.top() + *playhead as f32 * *zoom - *scroll_y;
    let playhead_for_new_part = *playhead;
    if let Some(i) = delete_voice {
        changed |= ctx.delete_voice_part(i);
    }
    if let Some((i, dur)) = new_part {
        ctx.add_voice_part(i, playhead_for_new_part, dur);
        changed = true;
    }
    if let Some(i) = delete_track {
        if ctx.delete_track(i) {
            if i < widths.len() {
                widths.remove(i);
            }
            changed = true;
        }
    }
    ui.ctx().data_mut(|d| d.insert_persisted(widths_id, widths));
    painter.with_clip_rect(timeline).line_segment(
        [
            Pos2::new(timeline.left(), y),
            Pos2::new(timeline.right(), y),
        ],
        Stroke::new(2.0_f32, theme.playhead_c32()),
    );
    if y >= timeline.top() && y <= timeline.bottom() {
        let tri = vec![
            Pos2::new(timeline.left(), y - 4.5),
            Pos2::new(timeline.left() + 7.0, y),
            Pos2::new(timeline.left(), y + 4.5),
        ];
        painter
            .with_clip_rect(area)
            .add(egui::Shape::convex_polygon(
                tri,
                theme.playhead_c32(),
                Stroke::NONE,
            ));
    }
    changed
}

fn draw_eq_knob(
    ui: &mut egui::Ui,
    label: &str,
    average: &mut f32,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
) -> (bool, egui::Response) {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::click_and_drag());
    let mut changed = false;
    if r.dragged() {
        let delta = ui.input(|i| i.pointer.delta().y) * 0.15;
        *average = (*average - delta).clamp(-12.0, 12.0);
        changed = true;
    }
    if r.double_clicked() {
        *average = 0.0;
        changed = true;
    }

    let center = rect.center() + Vec2::new(0.0, -3.0);
    let radius = 13.5;
    let t = ((*average + 12.0) / 24.0).clamp(0.0, 1.0);
    let start_angle = std::f32::consts::PI * 0.75;
    let total_angle = std::f32::consts::PI * 1.5;
    let current_angle = start_angle + total_angle * t;

    let painter = ui.painter();
    painter.circle_filled(center, radius, theme.bg_header_c32());
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(1.5_f32, theme.grid_line_bar_c32()),
    );

    let steps = 18;
    let inactive_arc: Vec<Pos2> = (0..=steps)
        .map(|s| {
            let a = start_angle + total_angle * (s as f32 / steps as f32);
            center + Vec2::new(a.cos(), a.sin()) * (radius + 2.5)
        })
        .collect();
    painter.add(egui::Shape::line(
        inactive_arc,
        Stroke::new(1.8_f32, theme.grid_line_sub_c32().gamma_multiply(0.4)),
    ));

    let center_angle = start_angle + total_angle * 0.5;
    let (arc_from, arc_to) = if current_angle >= center_angle {
        (center_angle, current_angle)
    } else {
        (current_angle, center_angle)
    };
    let active_steps = 12;
    let active_arc: Vec<Pos2> = (0..=active_steps)
        .map(|s| {
            let a = arc_from + (arc_to - arc_from) * (s as f32 / active_steps as f32);
            center + Vec2::new(a.cos(), a.sin()) * (radius + 2.5)
        })
        .collect();
    painter.add(egui::Shape::line(
        active_arc,
        Stroke::new(2.5_f32, theme.accent_c32()),
    ));

    painter.line_segment(
        [
            center,
            center + Vec2::new(current_angle.cos(), current_angle.sin()) * (radius - 3.0),
        ],
        Stroke::new(2.0_f32, theme.text_primary_c32()),
    );

    let val_str = format!("{:+.1}dB", *average);
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 1.0),
        egui::Align2::CENTER_BOTTOM,
        val_str,
        egui::FontId::monospace(8.0),
        theme.text_primary_c32(),
    );

    let r = r.on_hover_text(format!(
        "{label}: {:+.1} dB ({})",
        *average,
        lang.tr("duplo clique para 0 dB", "double-click for 0 dB")
    ));
    (changed, r)
}

pub fn draw_eq(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    rack: &mut crate::audio::FxRackConfig,
) -> bool {
    draw_eq_with_lang(ui, theme, rack, crate::config::AppLanguage::PtBr)
}

pub fn draw_eq_with_lang(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    rack: &mut crate::audio::FxRackConfig,
    lang: crate::config::AppLanguage,
) -> bool {
    let before = rack.clone();
    ui.horizontal(|ui| {
        ui.checkbox(&mut rack.master_enabled, "Master");
        ui.checkbox(&mut rack.eq.enabled, lang.tr("EQ ativo", "EQ active"));
        if ui.small_button(lang.tr("Reset", "Reset")).clicked() {
            rack.eq.gains = [0.0; 31];
        }
    });
    ui.columns(4, |columns| {
        for (column, (label, range)) in [
            (lang.tr("Graves", "Low"), 0..9),
            (lang.tr("Médios B.", "Low Mid"), 9..16),
            (lang.tr("Médios A.", "High Mid"), 16..22),
            (lang.tr("Agudos", "High"), 22..31),
        ]
        .into_iter()
        .enumerate()
        {
            columns[column].vertical(|ui| {
                let mut average =
                    rack.eq.gains[range.clone()].iter().sum::<f32>() / range.len() as f32;
                let (changed, _r) = draw_eq_knob(ui, label, &mut average, theme, lang);
                if changed {
                    let old_avg =
                        rack.eq.gains[range.clone()].iter().sum::<f32>() / range.len() as f32;
                    let delta = average - old_avg;
                    for g in &mut rack.eq.gains[range.clone()] {
                        *g = (*g + delta).clamp(-12.0, 12.0);
                    }
                }
                ui.add(
                    egui::Label::new(RichText::new(label).size(9.0).color(theme.text_muted_c32()))
                        .truncate(),
                );
            });
        }
    });
    let (outer, r) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 110.0),
        egui::Sense::click_and_drag(),
    );
    let rect = Rect::from_min_max(
        outer.min + Vec2::new(27.0, 6.0),
        outer.max - Vec2::new(2.0, 16.0),
    );

    // Fundo escuro do analisador com borda suave
    ui.painter()
        .rect_filled(rect, Rounding::same(3.0), theme.bg_canvas_c32());
    ui.painter().rect_stroke(
        rect,
        Rounding::same(3.0),
        Stroke::new(0.5_f32, theme.grid_line_sub_c32().gamma_multiply(0.6)),
    );

    let freqs = crate::audio::ISO_31_BAND_FREQS;
    let x = |f: f32| rect.left() + (f / 20.0).ln() / 1000.0f32.ln() * rect.width();
    for (freq, label) in [
        (20.0, "20 Hz"),
        (100.0, "100"),
        (1000.0, "1k"),
        (5000.0, "5k"),
        (20000.0, "20k"),
    ] {
        let fx = x(freq);
        ui.painter().line_segment(
            [Pos2::new(fx, rect.top()), Pos2::new(fx, rect.bottom())],
            Stroke::new(0.5_f32, theme.grid_line_sub_c32().gamma_multiply(0.35)),
        );
        ui.painter().text(
            Pos2::new(
                fx.clamp(rect.left() + 18.0, rect.right() - 14.0),
                outer.bottom(),
            ),
            egui::Align2::CENTER_BOTTOM,
            label,
            egui::FontId::monospace(8.0),
            theme.text_muted_c32(),
        );
    }
    for gain in [-12.0, 0.0, 12.0] {
        let y = rect.center().y - gain / 24.0 * rect.height();
        ui.painter().text(
            Pos2::new(outer.left(), y.clamp(rect.top() + 6.0, rect.bottom() - 6.0)),
            egui::Align2::LEFT_CENTER,
            format!("{gain:+.0} dB"),
            egui::FontId::monospace(8.0),
            theme.text_muted_c32(),
        );
        let stroke_w = if gain == 0.0 { 0.8_f32 } else { 0.5_f32 };
        let stroke_c = if gain == 0.0 {
            theme.grid_line_bar_c32()
        } else {
            theme.grid_line_sub_c32().gamma_multiply(0.4)
        };
        ui.painter().line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(stroke_w, stroke_c),
        );
    }
    if let Some(p) = r.hover_pos().or(r.interact_pointer_pos()) {
        let f = 20.0 * 1000.0f32.powf(((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        let idx = (0..31)
            .min_by(|&a, &b| {
                (freqs[a] / f)
                    .ln()
                    .abs()
                    .total_cmp(&(freqs[b] / f).ln().abs())
            })
            .unwrap();
        if r.double_clicked() {
            rack.eq.gains[idx] = 0.0;
        } else if r.dragged() || r.clicked() {
            let previous = if r.dragged() {
                p.x - ui.input(|i| i.pointer.delta().x)
            } else {
                p.x
            };
            let lo = previous.min(p.x);
            let hi = previous.max(p.x);
            let gain = ((rect.center().y - p.y) / rect.height() * 24.0).clamp(-12.0, 12.0);
            for i in 0..31 {
                if i == idx || (x(freqs[i]) >= lo && x(freqs[i]) <= hi) {
                    rack.eq.gains[i] = gain;
                }
            }
        }
        r.on_hover_text(format!("{} Hz · {:+.1} dB", freqs[idx], rack.eq.gains[idx]));
    }
    let points: Vec<Pos2> = (0..31)
        .map(|i| {
            Pos2::new(
                x(freqs[i]),
                rect.center().y - rack.eq.gains[i] / 24.0 * rect.height(),
            )
        })
        .collect();

    // Preenchimento de gradiente espectral translúcido sob a curva
    let zero_y = rect.center().y;
    for i in 0..30 {
        let p1 = points[i];
        let p2 = points[i + 1];
        let poly = vec![Pos2::new(p1.x, zero_y), p1, p2, Pos2::new(p2.x, zero_y)];
        ui.painter().add(egui::Shape::convex_polygon(
            poly,
            theme.accent_c32().gamma_multiply(0.18),
            Stroke::NONE,
        ));
    }

    ui.painter().add(egui::Shape::line(
        points,
        Stroke::new(2.0_f32, theme.accent_c32()),
    ));
    *rack != before
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn narrow_and_short_layouts_keep_the_timeline_and_do_not_edit_eq_when_idle() {
        for preset in [
            crate::gui::theme::ThemePreset::CleanLight,
            crate::gui::theme::ThemePreset::NordicSlate,
        ] {
            for count in [1, 4, 24] {
                for size in [
                    Vec2::new(280.0, 400.0),
                    Vec2::new(360.0, 700.0),
                    Vec2::new(600.0, 500.0),
                ] {
                    let ctx = egui::Context::default();
                    let mut tracks = SharedVec::from(vec![UTrack::default(); count]);
                    tracks[0].name =
                        "Um nome muito longo para testar reticências e alinhamento".into();
                    let mut parts = SharedVec::from(vec![UVoicePart::new("Voz", 0)]);
                    parts[0]
                        .notes
                        .push(crate::project::model::UNote::new("a", "C4", 100.0, 900.0));
                    let mut waves = SharedVec::new();
                    let mut active = 0;
                    let mut active_part = Some(0);
                    let mut playhead = 0.0;
                    let mut zoom = 0.05;
                    let mut x = 0.0;
                    let mut y = 0.0;
                    let mut manual = false;
                    let mut drag = None;
                    let mut meters = vec![];
                    let mut fx = crate::gui::fx_rack_dialog::FxRackDialogState::default();
                    let mut master = crate::audio::FxRackConfig::default();
                    master.eq.gains = std::array::from_fn(|i| i as f32 * 0.173 - 3.1);
                    let original = master.clone();
                    let theme = ThemeConfig::from_preset(preset);
                    for _ in 0..3 {
                        let output = ctx.run(
                            egui::RawInput {
                                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                                ..Default::default()
                            },
                            |ctx| {
                                egui::CentralPanel::default().show(ctx, |ui| {
                                    let mut arr_ctx = ArrangementContext {
                                        theme: &theme,
                                        tracks: &mut tracks,
                                        parts: &mut parts,
                                        wave_parts: &mut waves,
                                        active_track_index: &mut active,
                                        active_part_index: &mut active_part,
                                        playhead_ms: &mut playhead,
                                        px_per_ms: &mut zoom,
                                        bpm: 120.0,
                                        horizontal_scroll_offset: &mut x,
                                        vertical_scroll_offset: &mut y,
                                        horizontal_follow_user_override: &mut manual,
                                        drag_track: &mut drag,
                                        track_meters: &mut meters,
                                        is_playing: false,
                                        fx_rack_dialog_state: &mut fx,
                                        lang: crate::config::AppLanguage::PtBr,
                                        master_fx: &mut master,
                                        available_singers: &[],
                                        singer_to_activate: &mut None,
                                    };
                                    assert!(!draw_arrangement_view(ui, &mut arr_ctx));
                                    assert!(
                                        ui.min_rect().height() <= size.y,
                                        "layout overflow: {:?}",
                                        size
                                    );
                                });
                            },
                        );
                        assert!(!output.shapes.is_empty());
                    }
                    assert_eq!(master, original);
                }
            }
        }
    }
}

#[cfg(test)]
mod creation_tests {
    use super::*;
    #[test]
    fn clicking_new_track_keeps_meters_in_bounds_in_the_same_frame() {
        let ctx = egui::Context::default();
        let mut tracks = SharedVec::from(vec![UTrack::default()]);
        let mut parts = SharedVec::new();
        let mut waves = SharedVec::new();
        let mut active = 0;
        let mut active_part = None;
        let mut playhead = 0.0;
        let mut zoom = 0.05;
        let mut x = 0.0;
        let mut y = 0.0;
        let mut manual = false;
        let mut drag = None;
        let mut meters = vec![];
        let mut fx = crate::gui::fx_rack_dialog::FxRackDialogState::default();
        let mut master = crate::audio::FxRackConfig::default();
        let theme = ThemeConfig::default();
        let pos = Pos2::new(71.0, 17.0);
        for events in [
            vec![],
            vec![egui::Event::PointerMoved(pos)],
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 700.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let mut arr_ctx = ArrangementContext {
                            theme: &theme,
                            tracks: &mut tracks,
                            parts: &mut parts,
                            wave_parts: &mut waves,
                            active_track_index: &mut active,
                            active_part_index: &mut active_part,
                            playhead_ms: &mut playhead,
                            px_per_ms: &mut zoom,
                            bpm: 120.0,
                            horizontal_scroll_offset: &mut x,
                            vertical_scroll_offset: &mut y,
                            horizontal_follow_user_override: &mut manual,
                            drag_track: &mut drag,
                            track_meters: &mut meters,
                            is_playing: false,
                            fx_rack_dialog_state: &mut fx,
                            lang: crate::config::AppLanguage::PtBr,
                            master_fx: &mut master,
                            available_singers: &[],
                            singer_to_activate: &mut None,
                        };
                        draw_arrangement_view(ui, &mut arr_ctx);
                    });
                },
            );
        }
        assert_eq!(tracks.len(), 2, "test must actually click the add button");
        assert_eq!(meters.len(), tracks.len());
        assert_eq!(parts.len(), 1);
        assert_eq!(active, 1);
        assert_eq!(active_part, Some(0));
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;
    #[test]
    fn dragging_column_edge_resizes_only_that_column_and_keeps_the_width() {
        let ctx = egui::Context::default();
        let mut tracks = SharedVec::from(vec![UTrack::default(); 4]);
        let mut parts = SharedVec::new();
        let mut waves = SharedVec::new();
        let mut active = 0;
        let mut active_part = None;
        let mut playhead = 0.0;
        let mut zoom = 0.05;
        let mut x = 0.0;
        let mut y = 0.0;
        let mut manual = false;
        let mut drag = None;
        let mut meters = vec![];
        let mut fx = crate::gui::fx_rack_dialog::FxRackDialogState::default();
        let mut master = crate::audio::FxRackConfig::default();
        let theme = ThemeConfig::default();
        let mut draw = |events| {
            let mut edge = Rect::NOTHING;
            let mut widths = Vec::<f32>::new();
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 700.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let id = ui.id();
                        let mut arr_ctx = ArrangementContext {
                            theme: &theme,
                            tracks: &mut tracks,
                            parts: &mut parts,
                            wave_parts: &mut waves,
                            active_track_index: &mut active,
                            active_part_index: &mut active_part,
                            playhead_ms: &mut playhead,
                            px_per_ms: &mut zoom,
                            bpm: 120.0,
                            horizontal_scroll_offset: &mut x,
                            vertical_scroll_offset: &mut y,
                            horizontal_follow_user_override: &mut manual,
                            drag_track: &mut drag,
                            track_meters: &mut meters,
                            is_playing: false,
                            fx_rack_dialog_state: &mut fx,
                            lang: crate::config::AppLanguage::PtBr,
                            master_fx: &mut master,
                            available_singers: &[],
                            singer_to_activate: &mut None,
                        };
                        assert!(!draw_arrangement_view(ui, &mut arr_ctx));
                        edge = ctx
                            .read_response(id.with(("resize_track", 0usize)))
                            .unwrap()
                            .rect;
                        widths = ctx.data_mut(|d| {
                            d.get_persisted::<Vec<f32>>(id.with("track_column_widths"))
                                .unwrap()
                        });
                    });
                },
            );
            (edge, widths)
        };
        let (edge, initial) = draw(vec![]);
        let start = edge.center();
        draw(vec![
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        let moved = start + Vec2::new(35.0, 0.0);
        draw(vec![egui::Event::PointerMoved(moved)]);
        let (_, resized) = draw(vec![egui::Event::PointerButton {
            pos: moved,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        let (_, held) = draw(vec![]);
        assert!((resized[0] - initial[0] - 35.0).abs() < 0.01);
        assert_eq!(resized[1..], initial[1..]);
        assert_eq!(held, resized);
    }
}
