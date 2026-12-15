#[cfg_attr(target_os = "macos", allow(dead_code))]
mod edit;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod file;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod help;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod language;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod playback;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod singers;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod tools;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod tracks;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod view;
#[cfg_attr(target_os = "macos", allow(dead_code))]
mod vocal_modes;
use super::KamafeuStudioApp;
use crate::gui::types::EditTool;
use eframe::egui::{self, Frame, TopBottomPanel};
use std::path::PathBuf;

impl KamafeuStudioApp {
    pub(crate) fn render_menu_bar(&mut self, ctx: &egui::Context) {
        self.render_in_window_menu_bar(ctx);
    }

    fn render_in_window_menu_bar(&mut self, ctx: &egui::Context) {
        let is_mobile = super::touch_first_layout(ctx);

        if is_mobile {
            self.render_mobile_menu_bar(ctx);
            if self.mobile_menu_open {
                self.render_mobile_menu_drawer(ctx);
            }
            return;
        }

        TopBottomPanel::top("top_menu_bar")
            .exact_height(30.0)
            .frame(Frame::none().fill(self.config.theme.bg_panel_c32()))
            .show(ctx, |ui| {
                // The main menu is quiet desktop navigation: clean typography at
                // rest and a soft borderless pill on hover/open.
                ui.style_mut().spacing.button_padding = egui::vec2(7.0, 3.0);
                ui.scope(|ui| {
                    let theme = &self.config.theme;
                    let visuals = ui.visuals_mut();
                    visuals.widgets.inactive.bg_fill = egui::Color32::TRANSPARENT;
                    visuals.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
                    visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
                    visuals.widgets.inactive.rounding = egui::Rounding::same(5.0);
                    visuals.widgets.hovered.bg_fill = theme.c32_alpha(theme.bg_header, 0.72);
                    visuals.widgets.hovered.weak_bg_fill =
                        theme.c32_alpha(theme.bg_header, 0.72);
                    visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
                    visuals.widgets.hovered.rounding = egui::Rounding::same(5.0);
                    visuals.widgets.open.bg_fill = theme.c32_alpha(theme.accent_color, 0.16);
                    visuals.widgets.open.weak_bg_fill =
                        theme.c32_alpha(theme.accent_color, 0.16);
                    visuals.widgets.open.bg_stroke = egui::Stroke::new(
                        0.7_f32,
                        theme.c32_alpha(theme.accent_color, 0.36),
                    );
                    visuals.widgets.open.rounding = egui::Rounding::same(5.0);

                    ui.horizontal_centered(|ui| {
                        ui.add_space(4.0);
                        ui.spacing_mut().item_spacing = egui::Vec2::new(2.0, 0.0);
                        self.menu_file(ui);
                        self.menu_edit(ui);
                        self.menu_tracks(ui);
                        self.menu_vocal_modes(ui);
                        self.menu_singers(ui);
                        self.menu_view(ui, ctx);
                        self.menu_playback(ui);
                        self.menu_tools(ui);
                        self.menu_language(ui);
                        if ui
                            .button(self.config.language.tr("Pacotes", "Packages"))
                            .clicked()
                        {
                            self.packages_window_open = true;
                            ui.close_menu();
                        }
                        self.menu_help(ui);

                        // ==========================================
                        // DIREITA: PÍLULA DE STATUS DO PROJETO & VERSÃO
                        // ==========================================
                        let lang = self.config.language;
                        let project_display_name = if let Some(ref path) = self.current_project_path
                        {
                            path.file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("project.aps")
                                .to_string()
                        } else {
                            let stem = self.project.name.trim();
                            if stem.is_empty() {
                                lang.tr("Novo Projeto", "New Project").to_string()
                            } else {
                                stem.to_string()
                            }
                        };

                        let title_text = if self.is_dirty {
                            format!(
                                "{} {}",
                                project_display_name,
                                lang.tr("(Não salvo)", "(Unsaved)")
                            )
                        } else {
                            project_display_name.clone()
                        };

                        let theme = &self.config.theme;
                        let is_light = theme.is_light();
                        let (badge_bg, badge_border, badge_fg, badge_icon, badge_tooltip) =
                            if self.is_dirty {
                                (
                                    theme.c32_alpha(
                                        theme.semantic.warning,
                                        if is_light { 0.14 } else { 0.16 },
                                    ),
                                    egui::Stroke::new(
                                        0.7_f32,
                                        theme.c32_alpha(
                                            theme.semantic.warning,
                                            if is_light { 0.42 } else { 0.48 },
                                        ),
                                    ),
                                    theme.warning_c32(),
                                    "●",
                                    lang.tr(
                                        "Projeto modificado (não salvo). Clique aqui ou use Ctrl+S / Cmd+S para salvar agora.",
                                        "Project modified (unsaved). Click here or press Ctrl+S / Cmd+S to save now.",
                                    ),
                                )
                            } else {
                                (
                                    theme.c32_alpha(theme.bg_header, 0.65),
                                    egui::Stroke::new(
                                        0.7_f32,
                                        theme.c32_alpha(theme.grid_line_sub, 0.55),
                                    ),
                                    theme.text_primary_c32(),
                                    "•",
                                    lang.tr(
                                        "Projeto salvo no disco. Clique para salvar novamente ou salvar cópia.",
                                        "Project saved to disk. Click to save again or save copy.",
                                    ),
                                )
                            };

                        let version_fg = theme.text_muted_c32();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(6.0);
                            let badge_btn = egui::Button::new(
                                egui::RichText::new(format!("{} {}", badge_icon, title_text))
                                    .size(10.5)
                                    .color(badge_fg),
                            )
                            .min_size(egui::Vec2::new(0.0, 21.0))
                            .fill(badge_bg)
                            .stroke(badge_border)
                            .rounding(egui::Rounding::same(6.0));

                            let resp = ui.add(badge_btn).on_hover_text(badge_tooltip);
                            if resp.clicked() {
                                self.save_project();
                            }

                            ui.add_space(2.0);
                            let version_badge = egui::Button::new(
                                egui::RichText::new(format!("v{}", crate::APP_VERSION))
                                    .monospace()
                                    .size(10.0)
                                    .color(version_fg),
                            )
                            .min_size(egui::Vec2::new(0.0, 21.0))
                            .fill(egui::Color32::TRANSPARENT)
                            .stroke(egui::Stroke::NONE)
                            .rounding(egui::Rounding::same(5.0));

                            let version_resp = ui.add(version_badge).on_hover_text(lang.tr(
                                &format!(
                                    "Kamafeu Studio v{} ({})\nCodinome: {}\nMotor de Síntese de Voz & DAW",
                                    crate::APP_VERSION,
                                    crate::APP_CODENAME,
                                    crate::APP_CODENAME
                                ),
                                &format!(
                                    "Kamafeu Studio v{} ({})\nCodename: {}\nVoice Synthesis Engine & DAW",
                                    crate::APP_VERSION,
                                    crate::APP_CODENAME,
                                    crate::APP_CODENAME
                                ),
                            ));
                            if version_resp.clicked() {
                                self.shortcuts_guide_open = true;
                            }
                        });
                    });
                });

                let menu_rect = ui.max_rect();
                ui.painter().line_segment(
                    [menu_rect.left_bottom(), menu_rect.right_bottom()],
                    egui::Stroke::new(
                        0.7_f32,
                        self.config
                            .theme
                            .c32_alpha(self.config.theme.grid_line_sub, 0.45),
                    ),
                );
            });
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    fn render_mobile_menu_bar(&mut self, ctx: &egui::Context) {
        let lang = self.config.language;
        let bg_panel = self.config.theme.bg_panel_c32();
        let accent = self.config.theme.accent_c32();
        let card_bg = self.config.theme.card_bg_c32();
        let text_primary = self.config.theme.text_primary_c32();

        TopBottomPanel::top("mobile_top_bar")
            .exact_height(52.0)
            .frame(Frame::none().fill(bg_panel))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(4.0);
                    let menu_btn = egui::Button::new(
                        egui::RichText::new("☰ Menu")
                            .strong()
                            .size(12.0)
                            .color(accent),
                    )
                    .min_size(egui::Vec2::new(92.0, 44.0))
                    .fill(card_bg)
                    .stroke(egui::Stroke::new(1.0_f32, accent))
                    .rounding(egui::Rounding::same(5.0));

                    if ui.add(menu_btn).clicked() {
                        self.mobile_menu_open = !self.mobile_menu_open;
                    }

                    ui.add_space(4.0);

                    // Project Title
                    let project_name = if let Some(ref path) = self.current_project_path {
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("project.aps")
                            .to_string()
                    } else {
                        let stem = self.project.name.trim();
                        if stem.is_empty() {
                            lang.tr("Novo Projeto", "New Project").to_string()
                        } else {
                            stem.to_string()
                        }
                    };

                    let title_text = if self.is_dirty {
                        format!("* {project_name}")
                    } else {
                        project_name
                    };

                    ui.label(egui::RichText::new(title_text).strong().size(11.5).color(
                        if self.is_dirty {
                            ui.visuals().warn_fg_color
                        } else {
                            text_primary
                        },
                    ));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(4.0);
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("💾").size(14.0))
                                    .min_size(egui::Vec2::new(44.0, 44.0)),
                            )
                            .on_hover_text(lang.tr("Salvar Projeto", "Save Project"))
                            .clicked()
                        {
                            self.save_project();
                        }

                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("⚙").size(14.0))
                                    .min_size(egui::Vec2::new(44.0, 44.0)),
                            )
                            .on_hover_text(lang.tr("Preferências", "Preferences"))
                            .clicked()
                        {
                            self.preferences_window_open = true;
                        }
                    });
                });
            });
    }

    #[cfg_attr(target_os = "macos", allow(dead_code))]
    fn render_mobile_menu_drawer(&mut self, ctx: &egui::Context) {
        let lang = self.config.language;
        let theme = &self.config.theme;

        let drawer_width = ctx.screen_rect().width().min(360.0).max(220.0);
        let drawer_height = (ctx.screen_rect().height() - 52.0).max(180.0);

        egui::Window::new(lang.tr("Menu Principal", "Main Menu"))
            .id(egui::Id::new("mobile_main_menu_drawer"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::LEFT_TOP, egui::Vec2::new(0.0, 52.0))
            .default_size(egui::Vec2::new(drawer_width, drawer_height))
            .frame(
                Frame::window(&ctx.style())
                    .fill(theme.bg_panel_c32())
                    .rounding(egui::Rounding::same(0.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .drag_to_scroll(true)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::new(0.0, 6.0);

                        ui.horizontal(|ui| {
                            ui.heading(lang.tr("Navegação", "Navigation"));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("✖").clicked() {
                                        self.mobile_menu_open = false;
                                    }
                                },
                            );
                        });
                        ui.separator();

                        // Categorias em CollapsingHeader com touch targets confortáveis
                        ui.collapsing(lang.tr("📁 Arquivo", "📁 File"), |ui| {
                            self.menu_file(ui);
                        });

                        ui.collapsing(lang.tr("✏️ Editar", "✏️ Edit"), |ui| {
                            self.menu_edit(ui);
                        });

                        ui.collapsing(lang.tr("🎚️ Faixas", "🎚️ Tracks"), |ui| {
                            self.menu_tracks(ui);
                        });

                        ui.collapsing(lang.tr("🎤 Modos Vocais", "🎤 Vocal Modes"), |ui| {
                            self.menu_vocal_modes(ui);
                        });

                        ui.collapsing(
                            lang.tr("👤 Cantores & Voicebanks", "👤 Singers & Voicebanks"),
                            |ui| {
                                self.menu_singers(ui);
                            },
                        );

                        ui.collapsing(lang.tr("🛠️ Ferramentas", "🛠️ Tools"), |ui| {
                            self.menu_tools(ui);
                        });

                        ui.collapsing(lang.tr("👁️ Exibir", "👁️ View"), |ui| {
                            self.menu_view(ui, ctx);
                        });

                        ui.collapsing(lang.tr("▶️ Reprodução", "▶️ Playback"), |ui| {
                            self.menu_playback(ui);
                        });

                        ui.collapsing(lang.tr("🌐 Idioma / Language", "🌐 Language"), |ui| {
                            self.menu_language(ui);
                        });

                        ui.separator();

                        if ui
                            .button(lang.tr("📦 Gerenciador de Pacotes", "📦 Package Manager"))
                            .clicked()
                        {
                            self.packages_window_open = true;
                            self.mobile_menu_open = false;
                        }

                        if ui
                            .button(lang.tr("❓ Guia de Atalhos & Ajuda", "❓ Shortcuts & Help"))
                            .clicked()
                        {
                            self.shortcuts_guide_open = true;
                            self.mobile_menu_open = false;
                        }
                    });
            });
    }
}
