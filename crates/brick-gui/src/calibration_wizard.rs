use brick_core::FitProfile;
use brick_fit::{CalibrationSelections, CALIBRATION_STEP_DELTAS_MM};
use eframe::egui;

pub enum CalibrationAction {
    None,
    ExportOrca,
    Export3mf,
    ExportStlZip,
    SaveAndApply(FitProfile),
}

pub struct CalibrationWizard {
    pub open: bool,
    pub step: u8,
    pub selections: CalibrationSelections,
    pub profile_name: String,
}

impl Default for CalibrationWizard {
    fn default() -> Self {
        Self {
            open: false,
            step: 1,
            selections: CalibrationSelections::default(),
            profile_name: "Snapmaker U1 Calibrated".to_string(),
        }
    }
}

impl CalibrationWizard {
    pub fn show(&mut self, ctx: &egui::Context, base_profile: &FitProfile) -> CalibrationAction {
        if !self.open {
            return CalibrationAction::None;
        }

        let mut action = CalibrationAction::None;
        let mut keep_open = self.open;

        egui::Window::new("Snapmaker U1 Clutch Calibration Wizard")
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(true)
            .default_width(640.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.step, 1, "Step 1: Print Calibration Plate");
                    ui.selectable_value(&mut self.step, 2, "Step 2: Pick Best Fits (1–5)");
                });
                ui.separator();

                if self.step == 1 {
                    ui.heading("Step 1 — Print the Numbered 20-Piece Calibration Plate");
                    ui.add_space(4.0);
                    ui.label(
                        "Exports 20 numbered test coupons (5 each of 3020 2×4 plates, 32123 axle-hole bushes, \
                         18654 pin-hole connectors, and 43093 axle-pins) with raised 1–5 number tags, stepping in \
                         0.050 mm increments around your active profile:\n\
                         • 1 = Loosest (-0.100 mm)   • 2 = Looser (-0.050 mm)   • 3 = Current Default (0.000 mm)\n\
                         • 4 = Tighter (+0.050 mm)   • 5 = Tightest (+0.100 mm)",
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Open in Snapmaker Orca (.3mf)").clicked() {
                            action = CalibrationAction::ExportOrca;
                        }
                        if ui.button("Download .3MF...").clicked() {
                            action = CalibrationAction::Export3mf;
                        }
                        if ui.button("Download STL (.zip)...").clicked() {
                            action = CalibrationAction::ExportStlZip;
                        }
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Next: Step 2 (Enter Test Results) →").clicked() {
                            self.step = 2;
                        }
                    });
                } else {
                    ui.heading("Step 2 — Test Against Genuine Bricks & Select 1–5");
                    ui.label(
                        "Test each physical feature against a genuine brick, axle, or Technic pin. \
                         Select the number (1 loosest → 5 tightest) that gives the cleanest clutch.",
                    );
                    ui.add_space(6.0);

                    let rows: [(&str, &str, &mut usize); 6] = [
                        (
                            "Studs",
                            "Snap a real brick onto top studs 1–5",
                            &mut self.selections.studs,
                        ),
                        (
                            "Inner walls",
                            "Snap coupons 1–5 onto a real baseplate/brick",
                            &mut self.selections.inner_walls,
                        ),
                        (
                            "Axle holes",
                            "Slide a real Technic axle into axle holes 1–5",
                            &mut self.selections.axle_holes,
                        ),
                        (
                            "Pin holes",
                            "Click a real Technic pin into pin holes 1–5",
                            &mut self.selections.pin_holes,
                        ),
                        (
                            "Axles",
                            "Insert printed axles 1–5 into a real Technic beam",
                            &mut self.selections.axles,
                        ),
                        (
                            "Pins",
                            "Click printed pins 1–5 into a real Technic beam",
                            &mut self.selections.pins,
                        ),
                    ];

                    egui::Grid::new("calib_grid")
                        .num_columns(3)
                        .spacing([12.0, 8.0])
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong("Fit Zone");
                            ui.strong("Physical Test");
                            ui.strong("Best Fit (0.050 mm steps)");
                            ui.end_row();

                            for (label, hint, val) in rows {
                                ui.strong(label);
                                ui.label(egui::RichText::new(hint).weak().size(12.0));
                                ui.horizontal(|ui| {
                                    for choice in 1..=5 {
                                        let delta = CALIBRATION_STEP_DELTAS_MM[choice - 1];
                                        let btn_text = if choice == 3 {
                                            "3 (Def)".to_string()
                                        } else {
                                            format!("{choice} ({:+.2})", delta)
                                        };
                                        ui.selectable_value(val, choice, btn_text);
                                    }
                                });
                                ui.end_row();
                            }
                        });

                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Save as profile:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.profile_name)
                                .desired_width(220.0),
                        );
                        if ui.button("Save & Apply Fit Profile").clicked() {
                            let new_prof = self
                                .selections
                                .apply_to_profile(base_profile, self.profile_name.clone());
                            action = CalibrationAction::SaveAndApply(new_prof);
                        }
                        if ui.button("Reset to 3").clicked() {
                            self.selections = CalibrationSelections::default();
                        }
                    });
                }
            });

        self.open = keep_open;
        if matches!(action, CalibrationAction::SaveAndApply(_)) {
            self.open = false;
        }
        action
    }
}
