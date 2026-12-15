use crate::gui::KamafeuStudioApp;
use eframe::egui;

impl KamafeuStudioApp {
    pub(crate) fn render_voicebank_diagnostic_dialog(&mut self, ctx: &egui::Context) {
        if !self.voicebank_diagnostic_open {
            return;
        }

        let refresh_report = self.voicebank.as_ref().is_some_and(|voicebank| {
            self.voicebank_diagnostic_report
                .as_ref()
                .is_none_or(|report| report.root_path != voicebank.root_path)
        });
        if refresh_report {
            self.voicebank_diagnostic_report = self
                .voicebank
                .as_ref()
                .map(crate::oto::Voicebank::diagnostic_report);
        }
        let lang = self.config.language;
        let mut is_open = self.voicebank_diagnostic_open;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("voicebank_diagnostic_native_viewport"),
            egui::ViewportBuilder::default()
                .with_title(lang.tr("Diagnóstico de Integridade do Voicebank - Kamafeu Studio", "Voicebank Integrity Diagnostics - Kamafeu Studio"))
                .with_inner_size([600.0, 480.0])
                .with_min_inner_size([450.0, 340.0]),
            |ctx, _class| {
                    crate::gui::history::normalize_text_history_shortcuts(ctx);
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(
                            egui::RichText::new(lang.tr("Diagnóstico do Voicebank", "Voicebank Diagnostics"))
                                .strong()
                                .color(self.config.theme.success_c32()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(lang.tr("Atualizar", "Refresh")).clicked() {
                                self.voicebank_diagnostic_report = self
                                    .voicebank
                                    .as_ref()
                                    .map(crate::oto::Voicebank::diagnostic_report);
                            }
                            if ui.button(lang.tr("Fechar", "Close")).clicked() {
                                is_open = false;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);

                    if let Some(vb) = self.voicebank.as_ref() {
                        if let Some(report) = self.voicebank_diagnostic_report.as_ref() {
                        ui.label(egui::RichText::new(format!("{}: {}", lang.tr("Cantor", "Singer"), vb.name)).strong().size(13.0));
                        ui.label(egui::RichText::new(format!("{}: {}", lang.tr("Pasta", "Folder"), vb.root_path.display())).size(10.0).monospace().color(self.config.theme.text_muted_c32()));
                        ui.add_space(8.0);

                        egui::Grid::new("diag_grid")
                            .num_columns(2)
                            .spacing([16.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(egui::RichText::new(lang.tr("Total de Entradas no oto.ini:", "Total oto.ini Entries:")).strong());
                                ui.label(format!("{}", report.entry_count));
                                ui.end_row();

                                ui.label(egui::RichText::new(lang.tr("WAVs Válidos:", "Valid WAVs:")).strong());
                                ui.label(egui::RichText::new(format!("{}/{}", report.readable_wav_count, report.unique_wav_count)).color(if report.is_healthy() { self.config.theme.success_c32() } else { ui.visuals().warn_fg_color }));
                                ui.end_row();

                                ui.label(egui::RichText::new(lang.tr("Arquivos WAV Ausentes:", "Missing WAV Files:")).strong());
                                ui.label(egui::RichText::new(format!("{}", report.missing_wav_count)).color(if report.missing_wav_count == 0 { self.config.theme.success_c32() } else { ui.visuals().error_fg_color }));
                                ui.end_row();

                                ui.label(egui::RichText::new(lang.tr("WAVs Inválidos/Vazios:", "Invalid/Empty WAVs:")).strong());
                                ui.label(format!("{} / {}", report.invalid_wav_count, report.empty_wav_count));
                                ui.end_row();

                                ui.label(egui::RichText::new(lang.tr("Tempos do oto.ini suspeitos:", "Suspicious oto.ini timings:")).strong());
                                ui.label(format!("{}", report.invalid_oto_timing_count));
                                ui.end_row();

                                ui.label(egui::RichText::new(lang.tr("Taxas de Amostragem:", "Sample Rates:")).strong());
                                let rates = report.sample_rates.iter().map(|(rate, count)| format!("{rate} Hz ({count})")).collect::<Vec<_>>().join(", ");
                                ui.label(if rates.is_empty() { "—".to_string() } else { rates });
                                ui.end_row();

                                ui.label(egui::RichText::new(lang.tr("Tabela de Prefix/Suffix:", "Prefix/Suffix Table:")).strong());
                                ui.label(if vb.prefix_map.is_empty() { lang.tr("Nenhum prefix.map configurado", "No prefix.map configured") } else { lang.tr("prefix.map carregado", "prefix.map loaded") });
                                ui.end_row();
                            });

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(8.0);

                        ui.label(egui::RichText::new(lang.tr("Status de Integridade:", "Integrity Status:")).strong());
                        if report.is_healthy() {
                            ui.label(egui::RichText::new(lang.tr("[OK] Todas as amostras de áudio e configurações do oto.ini estão íntegras.", "[OK] All audio samples and oto.ini settings are intact.")).color(self.config.theme.success_c32()));
                        } else {
                            ui.label(egui::RichText::new(format!("{}: {} {}", lang.tr("[Aviso]", "[Warning]"), report.issues.len(), lang.tr("problemas encontrados. Veja a lista abaixo.", "problems found. See the list below."))).color(ui.visuals().error_fg_color));
                            egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                                for issue in report.issues.iter().take(100) {
                                    ui.label(egui::RichText::new(format!("{} · {} · {}", issue.alias, issue.wav_filename, issue.detail)).size(10.0).color(ui.visuals().text_color().linear_multiply(0.72)));
                                    ui.label(egui::RichText::new(format!("  Sugestão: {}", issue.suggestion())).size(9.0).italics().color(ui.visuals().text_color().linear_multiply(0.72)));
                                }
                            });
                        }
                        } else {
                            ui.label(egui::RichText::new(lang.tr("Não foi possível gerar o relatório deste voicebank.", "Could not generate a report for this voicebank.")).italics().color(self.config.theme.text_muted_c32()));
                        }
                    } else {
                        ui.label(egui::RichText::new(lang.tr("Nenhum voicebank carregado no momento.", "No voicebank currently loaded.")).italics().color(self.config.theme.text_muted_c32()));
                    }
                });
                if ctx.input(|i| i.viewport().close_requested()) {
                    is_open = false;
                }
            },
        );
        self.voicebank_diagnostic_open = is_open;
    }
}
