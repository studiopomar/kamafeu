use super::*;

impl KamafeuStudioApp {
    pub(super) fn menu_help(&mut self, ui: &mut egui::Ui) {
        let lang = self.config.language;
        ui.menu_button(lang.tr("Ajuda", "Help"), |ui| {
            if ui
                .button(lang.tr(
                    "Paleta de comandos... (Ctrl/Cmd+K)",
                    "Command Palette... (Ctrl/Cmd+K)",
                ))
                .clicked()
            {
                self.command_palette_open = true;
                self.command_palette_query.clear();
                self.command_palette_selected = 0;
                ui.close_menu();
            }
            if ui
                .button(lang.tr(
                    "Guia de Teclas de Atalho... (F1 / Cmd+?)",
                    "Keyboard Shortcuts Guide... (F1 / Cmd+?)",
                ))
                .clicked()
            {
                self.shortcuts_guide_open = true;
                ui.close_menu();
            }
            if ui
                .button(lang.tr("Modelos de Projeto...", "Project Templates..."))
                .clicked()
            {
                self.templates_dialog_open = true;
                ui.close_menu();
            }
            if ui
                .button(lang.tr("Diagnóstico do Voicebank...", "Voicebank Diagnostics..."))
                .clicked()
            {
                self.voicebank_diagnostic_open = true;
                ui.close_menu();
            }
            if ui
                .button(lang.tr("Validar Projeto...", "Validate Project..."))
                .clicked()
            {
                self.project_diagnostic_open = true;
                ui.close_menu();
            }
            if ui
                .button(lang.tr("Pacotes adicionais...", "Additional Packages..."))
                .clicked()
            {
                self.packages_window_open = true;
                ui.close_menu();
            }
            if ui
                .button(lang.tr("Mostrar Dica dos Painéis (10s)", "Show Panel Tips (10s)"))
                .clicked()
            {
                self.panel_tips_created_at = Some(web_time::Instant::now());
                ui.close_menu();
            }
            if ui
                .checkbox(
                    &mut self.config.discord_rpc_enabled,
                    "Discord Rich Presence",
                )
                .clicked()
            {
                self.persist_config();
            }
            ui.separator();
            ui.label(
                egui::RichText::new(lang.tr(
                    &format!(
                        "Kamafeu Studio v{} ({})",
                        crate::APP_VERSION,
                        crate::APP_CODENAME
                    ),
                    &format!(
                        "Kamafeu Studio v{} ({})",
                        crate::APP_VERSION,
                        crate::APP_CODENAME
                    ),
                ))
                .strong()
                .size(11.5)
                .color(ui.visuals().text_color().linear_multiply(0.72)),
            );
            ui.label(
                egui::RichText::new(lang.tr(
                    "Motor Vocal OpenUTAU / UTAU em Rust",
                    "OpenUTAU / UTAU Vocal Engine in Rust",
                ))
                .size(9.5)
                .color(self.config.theme.text_muted_c32()),
            );
            ui.label(
                egui::RichText::new(lang.tr(
                    &format!("Codinome: {}", crate::APP_CODENAME),
                    &format!("Codename: {}", crate::APP_CODENAME),
                ))
                .size(9.0)
                .italics()
                .color(self.config.theme.text_muted_c32()),
            );
        });
    }
}
