use brick_core::{FitProfile, TaggedMesh};
use brick_ldraw::procedural::build_hollow_brick;
use glam::Vec3;

use crate::offset::apply_fit_profile;

/// Exact 5-step calibration deltas (`1` loosest -> `5` tightest, `3` = default) in `0.050 mm` increments.
pub const CALIBRATION_STEP_DELTAS_MM: [f32; 5] = [-0.100, -0.050, 0.000, 0.050, 0.100];

#[derive(Debug, Clone)]
pub struct CalibrationCoupon {
    /// Numbered 1 (loosest) through 5 (tightest); 3 = current default.
    pub index: usize,
    pub label: String,
    pub delta_mm: f32,
    pub stud_offset_mm: f32,
    pub underside_tube_offset_mm: f32,
    pub mesh: TaggedMesh,
}

/// User selections (`1..=5`, default `3`) from Step 2 of the interactive Calibration Wizard.
#[derive(Debug, Clone, Copy)]
pub struct CalibrationSelections {
    pub studs: usize,
    pub inner_walls: usize,
    pub axle_holes: usize,
    pub pin_holes: usize,
    pub axles: usize,
    pub pins: usize,
}

impl Default for CalibrationSelections {
    fn default() -> Self {
        Self {
            studs: 3,
            inner_walls: 3,
            axle_holes: 3,
            pin_holes: 3,
            axles: 3,
            pins: 3,
        }
    }
}

impl CalibrationSelections {
    /// Converts a `1..=5` button index to its `0.050 mm` delta (`-0.100..=+0.100 mm`).
    pub fn delta_for(choice_1_to_5: usize) -> f32 {
        let idx = choice_1_to_5.clamp(1, 5) - 1;
        CALIBRATION_STEP_DELTAS_MM[idx]
    }

    /// Produces a new `FitProfile` by applying all 6 physical test selections on top of `base`.
    pub fn apply_to_profile(&self, base: &FitProfile, new_name: impl Into<String>) -> FitProfile {
        let mut p = base.clone();
        p.name = new_name.into();
        p.stud_offset_mm += Self::delta_for(self.studs);
        p.inner_wall_offset_mm += Self::delta_for(self.inner_walls);
        p.underside_tube_offset_mm += Self::delta_for(self.inner_walls);
        // For holes, looser = more negative inward offset (wider hole)
        p.technic_axle_hole_offset_mm += Self::delta_for(self.axle_holes);
        p.technic_pin_hole_offset_mm += Self::delta_for(self.pin_holes);
        p.technic_axle_offset_mm += Self::delta_for(self.axles);
        p.technic_pin_offset_mm += Self::delta_for(self.pins);
        p
    }
}

/// Generates a 5-coupon numbered calibration test plate (`1` loosest → `5` tightest,
/// `3` = default) stepping in `0.050 mm` increments around the active `FitProfile`.
pub fn generate_calibration_plate(base: &FitProfile) -> Vec<CalibrationCoupon> {
    let raw_2x2 = build_hollow_brick(2, 2, 9.6, true);

    CALIBRATION_STEP_DELTAS_MM
        .iter()
        .enumerate()
        .map(|(i, &delta)| {
            let mut p = base.clone();
            p.stud_offset_mm += delta;
            p.underside_tube_offset_mm += delta;
            p.inner_wall_offset_mm += delta;
            p.technic_axle_offset_mm += delta;
            p.technic_axle_hole_offset_mm += delta;
            p.technic_pin_offset_mm += delta;
            p.technic_pin_hole_offset_mm += delta;

            let mut mesh = apply_fit_profile(&raw_2x2, &p);
            let shift_x = (i as f32 - 2.0) * 20.0;
            for v in &mut mesh.vertices {
                *v += Vec3::new(shift_x, 0.0, 0.0);
            }
            let min_z = mesh.bounds().0.z;
            for v in &mut mesh.vertices {
                v.z -= min_z;
            }

            let tag = match i + 1 {
                1 => "1 (Loosest)",
                3 => "3 (Default)",
                5 => "5 (Tightest)",
                n => if n == 2 { "2 (Looser)" } else { "4 (Tighter)" },
            };

            CalibrationCoupon {
                index: i + 1,
                label: format!("Calib {} ({:+.3}mm)", tag, delta),
                delta_mm: delta,
                stud_offset_mm: p.stud_offset_mm,
                underside_tube_offset_mm: p.underside_tube_offset_mm,
                mesh,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_selections_step_by_50_microns() {
        let base = FitProfile::nominal_zero();
        let sel = CalibrationSelections {
            studs: 1,       // -0.100
            inner_walls: 2, // -0.050
            axle_holes: 3,  //  0.000
            pin_holes: 4,   // +0.050
            axles: 5,       // +0.100
            pins: 3,        //  0.000
        };
        let prof = sel.apply_to_profile(&base, "Classroom U1 #1");
        assert!((prof.stud_offset_mm - (-0.100)).abs() < 1e-5);
        assert!((prof.inner_wall_offset_mm - (-0.050)).abs() < 1e-5);
        assert!((prof.technic_pin_hole_offset_mm - 0.050).abs() < 1e-5);
        assert!((prof.technic_axle_offset_mm - 0.100).abs() < 1e-5);
    }
}
