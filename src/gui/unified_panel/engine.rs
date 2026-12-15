use super::*;

pub(super) fn draw(
    ui: &mut egui::Ui,
    theme: &ThemeConfig,
    lang: crate::config::AppLanguage,
    render_threads: &mut u32,
    sample_rate: &mut u32,
    selected_resampler: &mut String,
    selected_wavtool: &mut String,
    render_flags: &mut String,
    custom_resampler_path: &mut Option<PathBuf>,
    custom_wavtool_path: &mut Option<PathBuf>,
    discord_rpc_enabled: &mut bool,
) {
    {
        // --- MOTOR RESAMPLER ---
        Frame::none()
                .fill(theme.elevated_surface_c32())
                .rounding(theme.ui_rounding())
                .stroke(theme.card_stroke())
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(lang.tr("Resampler (Afinador / DSP)", "Resampler (Tuner / DSP)"))
                            .strong()
                            .size(11.0)
                            .color(theme.accent_c32()),
                    );
                    ui.separator();

                    ui.label(RichText::new(lang.tr(
                        "Flags padrão do perfil de render",
                        "Render profile default flags",
                    )).size(10.0));
                    ui.add(
                        egui::TextEdit::singleline(render_flags)
                            .hint_text("ex: P86g-5Hb140"),
                    )
                    .on_hover_text(lang.tr(
                        "Estas flags são herdadas por todas as notas; a nota pode substituir tokens individualmente.",
                        "These flags are inherited by every note; notes can override individual tokens.",
                    ));

                    if crate::drivers::is_tainah_resampler_label(selected_resampler) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("✨ Flags Tainah:").size(9.0).color(theme.accent_c32()));
                            for (chip, tip) in [
                                ("A20", "+A20 (Arezamento Pop >3.5kHz)"),
                                ("s25", "+s25 (De-Esser Dinâmico)"),
                                ("W10", "+W10 (Calor de Peito ~220Hz)"),
                                ("T15", "+T15 (Tensão Vocal / Belting)"),
                                ("S15", "+S15 (Formante do Cantor ~3kHz)"),
                                ("G20", "+G20 (Growl Gutural)"),
                                ("U10", "+U10 (Saturação Analógica)"),
                                ("N25", "+N25 (Nasalidade BRAPA)"),
                                ("R50", "+R50 (R Rótico Retroflexo)"),
                            ] {
                                if ui.small_button(RichText::new(chip).size(9.0)).on_hover_text(tip).clicked() {
                                    if !render_flags.contains(chip) {
                                        render_flags.push_str(chip);
                                    }
                                }
                            }
                            if !render_flags.is_empty() && ui.small_button(RichText::new("Limpar").size(9.0)).clicked() {
                                render_flags.clear();
                            }
                        });
                    }

                    ui.horizontal(|ui| {
                        if ui
                            .radio_value(
                                selected_resampler,
                                crate::drivers::TAINAH_RESAMPLER_LABEL.to_string(),
                                lang.tr(
                                    "Tainah (Motor Principal Recomendado)",
                                    "Tainah (Primary Recommended Engine)",
                                ),
                            )
                            .clicked()
                        {
                            *custom_resampler_path = None;
                        }
                        ui.label(
                            RichText::new(lang.tr("● nativo multiplataforma", "● native multi-platform"))
                                .size(9.0)
                                .color(theme.accent_c32()),
                        );
                    });

                    ui.horizontal(|ui| {
                        if ui
                            .radio_value(
                                selected_resampler,
                                crate::drivers::TAINAH_NEURAL_RESAMPLER_LABEL.to_string(),
                                lang.tr(
                                    "Tainah Neural (WORLD + NSF Vocoder)",
                                    "Tainah Neural (WORLD + NSF Vocoder)",
                                ),
                            )
                            .clicked()
                        {
                            *custom_resampler_path = Some(
                                crate::drivers::KnownResampler::TainahNeural
                                    .find_executable()
                                    .unwrap_or_else(|| {
                                        crate::drivers::KnownResampler::TainahNeural.default_path()
                                    }),
                            );
                        }
                        ui.label(
                            RichText::new(lang.tr("● experimental hifi", "● experimental hifi"))
                                .size(9.0)
                                .color(theme.note_selected_stroke_c32()),
                        );
                    });

                    ui.horizontal(|ui| {
                        if ui
                            .radio_value(
                                selected_resampler,
                                "straycat-rs (UtaUtaUtau)".to_string(),
                                "straycat-rs (UtaUtaUtau)",
                            )
                            .clicked()
                        {
                            let profile = crate::drivers::KnownResampler::StraycatRs;
                            *custom_resampler_path = Some(
                                profile
                                    .find_executable()
                                    .unwrap_or_else(|| profile.default_path()),
                            );
                        }
                        if crate::drivers::KnownResampler::StraycatRs
                            .default_path()
                            .is_file()
                        {
                            ui.label(
                                RichText::new(lang.tr("● pronto", "● ready"))
                                    .size(9.0)
                                    .color(theme.accent_c32()),
                            );
                        }
                    });

                    ui.add_space(4.0);
                    let external_profile_selected = crate::drivers::KnownResampler::ALL
                        .into_iter()
                        .filter(|profile| {
                            *profile != crate::drivers::KnownResampler::StraycatRs
                        })
                        .any(|profile| {
                            selected_resampler == profile.label()
                                || selected_resampler.starts_with(profile.label())
                        });
                    egui::CollapsingHeader::new(
                        RichText::new(lang.tr("Outros Motores Externos (CLI)", "Other External Engines (CLI)"))
                            .size(10.0)
                            .color(theme.text_muted_c32()),
                    )
                    .default_open(external_profile_selected)
                    .show(ui, |ui| {
                        for profile in crate::drivers::KnownResampler::ALL {
                            if profile == crate::drivers::KnownResampler::StraycatRs {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                if ui
                                    .radio_value(
                                        selected_resampler,
                                        profile.label().to_string(),
                                        profile.label(),
                                    )
                                    .clicked()
                                {
                                    *custom_resampler_path = Some(
                                        profile
                                            .find_executable()
                                            .unwrap_or_else(|| profile.default_path()),
                                    );
                                    if matches!(
                                        profile,
                                        crate::drivers::KnownResampler::Catalina
                                            | crate::drivers::KnownResampler::TainahNeural
                                            | crate::drivers::KnownResampler::HifisamplerRs
                                    ) {
                                        let _ = crate::drivers::resampler_driver::
                                            ensure_hifisampler_profile_ready(profile);
                                    }
                                }
                                if matches!(
                                    profile,
                                    crate::drivers::KnownResampler::Catalina
                                        | crate::drivers::KnownResampler::TainahNeural
                                        | crate::drivers::KnownResampler::HifisamplerRs
                                ) {
                                    if let Ok(ref msg) =
                                        crate::drivers::resampler_driver::
                                            ensure_hifisampler_profile_ready(profile)
                                    {
                                        ui.label(
                                            RichText::new("ONNX pronto")
                                                .size(8.5)
                                                .color(theme.accent_c32()),
                                        )
                                        .on_hover_text(msg);
                                    }
                                }
                            });
                        }
                        #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
                        crate::gui::engine_install::draw(
                            ui,
                            selected_resampler,
                            custom_resampler_path.as_deref(),
                        );
                    });

                    {
                        ui.add_space(3.0);
                        if ui
                            .add_sized(
                                Vec2::new(ui.available_width(), 20.0),
                                egui::Button::new(
                                    RichText::new(lang.tr(
                                        "Procurar Resampler (.exe / bin)...",
                                        "Browse Resampler (.exe / bin)...",
                                    ))
                                    .size(9.5),
                                ),
                            )
                            .clicked()
                            {
                                if let Some(file) = crate::dialogs::FileDialog::new()
                                    .set_title(lang.tr("Selecionar executável de resampler", "Select resampler executable"))
                                    .pick_file()
                                {
                                    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
                                    *selected_resampler = crate::drivers::KnownResampler::ALL
                                        .into_iter()
                                        .find(|profile| profile.executable_names().iter().any(|candidate| candidate.eq_ignore_ascii_case(name)))
                                        .map(|profile| profile.label().to_string())
                                        .unwrap_or_else(|| "Personalizado (UTAU CLI)".to_string());
                                    *custom_resampler_path = Some(file);
                                }
                            }
                    }

                    #[cfg(unix)]
                    {
                        ui.add_space(6.0);
                        ui.separator();
                        let wine_found = crate::drivers::process::find_wine_executable();
                        ui.horizontal(|ui| {
                            if let Some(ref w) = wine_found {
                                let ver = crate::drivers::process::wine_version().unwrap_or_else(|| "Wine".to_string());
                                ui.label(
                                    RichText::new(format!("🍷 {}", ver))
                                        .size(9.0)
                                        .color(theme.accent_c32()),
                                )
                                .on_hover_text(format!("Wine: {}", w.display()));
                            } else {
                                ui.label(
                                    RichText::new(lang.tr("🍷 Wine não detectado", "🍷 Wine not detected"))
                                        .size(9.0)
                                        .color(ui.visuals().warn_fg_color),
                                )
                                .on_hover_text(lang.tr(
                                    "Necessário para executar resamplers .exe do Windows no macOS/Linux.",
                                    "Required to run Windows .exe resamplers on macOS/Linux.",
                                ));
                            }
                        });

                        ui.horizontal(|ui| {
                            if ui
                                .button(RichText::new(lang.tr("🔍 Detectar Wine", "🔍 Detect Wine")).size(9.0))
                                .on_hover_text(lang.tr(
                                    "Buscar automaticamente instalações do Wine no sistema (Homebrew, Whisky, CrossOver, etc)",
                                    "Automatically search for Wine installations in the system (Homebrew, Whisky, CrossOver, etc)",
                                ))
                                .clicked()
                            {
                                crate::drivers::process::rescan_wine_executable();
                            }

                            if ui
                                .button(RichText::new(lang.tr("Procurar Wine...", "Browse Wine...")).size(9.0))
                                .on_hover_text(lang.tr(
                                    "Selecionar manualmente o binário do Wine no disco",
                                    "Manually select the Wine binary on disk",
                                ))
                                .clicked()
                            {
                                if let Some(file) = crate::dialogs::FileDialog::new()
                                    .set_title(lang.tr("Selecionar executável do Wine", "Select Wine executable"))
                                    .pick_file()
                                {
                                    crate::drivers::process::set_custom_wine_path(Some(file));
                                    crate::drivers::process::rescan_wine_executable();
                                }
                            }
                        });
                    }
                });

        ui.add_space(8.0);

        // --- MOTOR WAVTOOL ---
        Frame::none()
            .fill(theme.elevated_surface_c32())
            .rounding(theme.ui_rounding())
            .stroke(theme.card_stroke())
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Wavtool (Splicer / Render)")
                        .strong()
                        .size(11.0)
                        .color(theme.accent_c32()),
                );
                ui.separator();

                ui.horizontal(|ui| {
                    if ui
                        .radio_value(
                            selected_wavtool,
                            "Galapagos (Nativo)".to_string(),
                            lang.tr("Galapagos (Recomendado)", "Galapagos (Recommended)"),
                        )
                        .clicked()
                    {
                        *custom_wavtool_path = None;
                    }
                    ui.label(
                        RichText::new(lang.tr("incluso", "included"))
                            .size(9.0)
                            .color(theme.accent_c32()),
                    );
                });

                ui.horizontal(|ui| {
                    if ui
                        .radio_value(
                            selected_wavtool,
                            "Andromeda (Alternativo)".to_string(),
                            lang.tr("Andromeda (Alternativo)", "Andromeda (Alternative)"),
                        )
                        .clicked()
                    {
                        *custom_wavtool_path = None;
                    }
                    ui.label(
                        RichText::new(lang.tr("incluso", "included"))
                            .size(9.0)
                            .color(theme.accent_c32()),
                    );
                });

                for profile in crate::drivers::KnownWavtool::ALL {
                    if let Some(exe_path) = profile.find_executable().filter(|p| p.is_file()) {
                        ui.horizontal(|ui| {
                            if ui
                                .radio_value(
                                    selected_wavtool,
                                    profile.label().to_string(),
                                    profile.label(),
                                )
                                .clicked()
                            {
                                *custom_wavtool_path = Some(exe_path);
                            }
                            ui.label(
                                RichText::new(lang.tr("detectado", "detected"))
                                    .size(8.5)
                                    .color(theme.accent_c32()),
                            );
                        });
                    }
                }

                if !selected_wavtool.contains("Nativo") && !selected_wavtool.contains("Native") {
                    ui.add_space(3.0);
                    if ui
                        .add_sized(
                            Vec2::new(ui.available_width(), 20.0),
                            egui::Button::new(
                                RichText::new(lang.tr(
                                    "Procurar Wavtool (.exe / bin)...",
                                    "Browse Wavtool (.exe / bin)...",
                                ))
                                .size(9.5),
                            ),
                        )
                        .clicked()
                    {
                        if let Some(file) = crate::dialogs::FileDialog::new()
                            .set_title(lang.tr(
                                "Selecionar executável de wavtool",
                                "Select wavtool executable",
                            ))
                            .pick_file()
                        {
                            *custom_wavtool_path = Some(file);
                            *selected_wavtool = "Personalizado (UTAU CLI)".to_string();
                        }
                    }
                }
            });

        ui.add_space(8.0);

        // --- PERFORMANCE & ÁUDIO ---
        Frame::none()
            .fill(theme.elevated_surface_c32())
            .rounding(theme.ui_rounding())
            .stroke(theme.card_stroke())
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(lang.tr("Saída de Áudio & Hardware", "Audio Output & Hardware"))
                        .strong()
                        .size(11.0)
                        .color(theme.accent_c32()),
                );
                ui.separator();

                ui.label(RichText::new("Sample Rate:").size(10.0));
                ui.columns(2, |cols| {
                    for (i, rate) in [44100, 48000].iter().enumerate() {
                        let is_selected = *sample_rate == *rate;
                        let (bg_color, text_color, stroke) = if is_selected {
                            (
                                theme.c32_alpha(theme.accent_color, 0.25),
                                theme.accent_c32(),
                                Stroke::new(1.2_f32, theme.accent_c32()),
                            )
                        } else {
                            (
                                theme.bg_header_c32(),
                                theme.text_primary_c32(),
                                Stroke::NONE,
                            )
                        };
                        let btn = egui::Button::new(
                            RichText::new(format!("{} Hz", rate))
                                .size(10.0)
                                .color(text_color)
                                .strong(),
                        )
                        .fill(bg_color)
                        .stroke(stroke)
                        .rounding(Rounding::same(3.0));

                        if cols[i]
                            .add_sized(Vec2::new(cols[i].available_width(), 20.0), btn)
                            .clicked()
                        {
                            *sample_rate = *rate;
                        }
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(lang.tr("Threads Render:", "Render Threads:")).size(10.0),
                    );
                    ui.add_sized(
                        Vec2::new(ui.available_width(), 18.0),
                        egui::Slider::new(render_threads, 1..=16),
                    );
                });

                ui.add_space(2.0);
                ui.checkbox(
                    discord_rpc_enabled,
                    RichText::new("Discord Rich Presence").size(10.0),
                );
            });
    }
}
