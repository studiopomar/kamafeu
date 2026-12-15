use crate::gui::KamafeuStudioApp;
use eframe::egui::{self, Frame, TopBottomPanel};

impl KamafeuStudioApp {
    pub(super) fn render_mobile_bottom_bar(&mut self, ctx: &egui::Context) {
        let lang = self.config.language;
        let theme = &self.config.theme;

        TopBottomPanel::bottom("mobile_bottom_nav_bar")
            .exact_height(68.0)
            .frame(
                Frame::none()
                    .fill(theme.bg_panel_c32())
                    .stroke(egui::Stroke::new(1.0_f32, theme.grid_line_sub_c32())),
            )
            .show(ctx, |ui| {
                let tab_width = (ui.available_width() / 4.0).max(64.0);
                egui::ScrollArea::horizontal()
                    .id_salt("mobile_bottom_nav_scroll")
                    .auto_shrink([false, true])
                    .drag_to_scroll(true)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let tabs = [
                                (
                                    crate::gui::types::MobileViewTab::PianoRoll,
                                    "🎹",
                                    lang.tr("Notas", "Notes"),
                                ),
                                (
                                    crate::gui::types::MobileViewTab::Arrangement,
                                    "🎚️",
                                    lang.tr("Faixas", "Tracks"),
                                ),
                                (
                                    crate::gui::types::MobileViewTab::Inspector,
                                    "ℹ️",
                                    lang.tr("Inspetor", "Inspector"),
                                ),
                                (
                                    crate::gui::types::MobileViewTab::Settings,
                                    "⚙️",
                                    lang.tr("Ajustes", "Settings"),
                                ),
                            ];

                            for (tab, icon, label) in tabs {
                                let is_selected = self.active_mobile_tab == tab;
                                let (bg, stroke, text_color) = if is_selected {
                                    (
                                        theme.c32_alpha(theme.accent_color, 0.25),
                                        egui::Stroke::new(1.2_f32, theme.accent_c32()),
                                        theme.accent_c32(),
                                    )
                                } else {
                                    (
                                        egui::Color32::TRANSPARENT,
                                        egui::Stroke::NONE,
                                        theme.text_muted_c32(),
                                    )
                                };

                                let btn = egui::Button::new(
                                    egui::RichText::new(format!("{icon}\n{label}"))
                                        .size(11.0)
                                        .strong()
                                        .color(text_color),
                                )
                                .min_size(egui::Vec2::new(tab_width - 4.0, 56.0))
                                .fill(bg)
                                .stroke(stroke)
                                .rounding(egui::Rounding::same(6.0));

                                if ui.add(btn).clicked() {
                                    self.active_mobile_tab = tab;
                                }
                            }
                        });
                    });
            });
    }
}
