use brick_core::{FitProfile, FitZone, TaggedMesh};
use brick_ldraw::procedural::{add_box, generate_procedural_brick};
use brick_ldraw::LDrawLibrary;
use glam::Vec3;

use crate::offset::apply_fit_profile;

/// Exact 5-step calibration deltas (`1` loosest -> `5` tightest, `3` = default) in `0.050 mm` increments.
pub const CALIBRATION_STEP_DELTAS_MM: [f32; 5] = [-0.100, -0.050, 0.000, 0.050, 0.100];

#[derive(Debug, Clone)]
pub struct CalibrationCoupon {
    /// Numbered 1 (loosest) through 5 (tightest); 3 = current default.
    pub index: usize,
    /// LDraw part ID (`"3020"`, `"32123"`, `"18654"`, `"43093"`).
    pub part_id: String,
    pub label: String,
    pub delta_mm: f32,
    pub stud_offset_mm: f32,
    pub underside_tube_offset_mm: f32,
    pub enable_support: bool,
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

/// Generates a 20-piece labeled calibration plate (`1` loosest → `5` tightest, `3` = default)
/// stepping in `0.050 mm` increments around the active `FitProfile`:
/// - 5 × `3020` (Plate 2×4): Studs + Inner walls / Underside tubes
/// - 5 × `32123` (Technic Bush 1/2 Smooth): Axle holes
/// - 5 × `18654` (Technic Pin Connector 1L): Pin holes (with build-plate support enabled)
/// - 5 × `43093` (Technic Axle Pin): Axles + Pins
///
/// Every piece includes an attached physical numbered tab (`1`–`5`) with raised 3D digits.
pub fn generate_calibration_plate(
    base: &FitProfile,
    mut ldraw: Option<&mut LDrawLibrary>,
) -> Vec<CalibrationCoupon> {
    let raw_3020 = load_calibration_raw(&mut ldraw, "3020");
    let raw_32123 = orient_bush_flat(load_calibration_raw(&mut ldraw, "32123"));
    let raw_18654 = orient_pin_hole_vertical(load_calibration_raw(&mut ldraw, "18654"));
    let raw_43093 = orient_axle_pin_upright(load_calibration_raw(&mut ldraw, "43093"));

    let scale = (base.print_scale_percent / 100.0).clamp(0.25, 10.0);
    let mut coupons = Vec::with_capacity(20);

    // 1. 5 x 3020 (Studs + Inner walls / Underside tubes)
    for (i, &delta) in CALIBRATION_STEP_DELTAS_MM.iter().enumerate() {
        let num = i + 1;
        let mut p = base.clone();
        p.stud_offset_mm += delta;
        p.inner_wall_offset_mm += delta;
        p.underside_tube_offset_mm += delta;

        let mut mesh = apply_fit_profile(&raw_3020, &p);
        attach_number_tag(&mut mesh, num, true, scale);
        coupons.push(CalibrationCoupon {
            index: num,
            part_id: "3020".to_string(),
            label: format!(
                "Fit test: 3020 number {} (Studs {:+.3}, Inner walls {:+.3})",
                num, p.stud_offset_mm, p.inner_wall_offset_mm
            ),
            delta_mm: delta,
            stud_offset_mm: p.stud_offset_mm,
            underside_tube_offset_mm: p.underside_tube_offset_mm,
            enable_support: false,
            mesh,
        });
    }

    // 2. 5 x 32123 (Axle holes)
    for (i, &delta) in CALIBRATION_STEP_DELTAS_MM.iter().enumerate() {
        let num = i + 1;
        let mut p = base.clone();
        p.technic_axle_hole_offset_mm += delta;

        let mut mesh = apply_fit_profile(&raw_32123, &p);
        attach_number_tag(&mut mesh, num, false, scale);
        coupons.push(CalibrationCoupon {
            index: num,
            part_id: "32123".to_string(),
            label: format!(
                "Fit test: 32123 number {} (Axle holes {:+.3})",
                num, p.technic_axle_hole_offset_mm
            ),
            delta_mm: delta,
            stud_offset_mm: p.stud_offset_mm,
            underside_tube_offset_mm: p.underside_tube_offset_mm,
            enable_support: false,
            mesh,
        });
    }

    // 3. 5 x 18654 (Pin holes, support enabled)
    for (i, &delta) in CALIBRATION_STEP_DELTAS_MM.iter().enumerate() {
        let num = i + 1;
        let mut p = base.clone();
        p.technic_pin_hole_offset_mm += delta;

        let mut mesh = apply_fit_profile(&raw_18654, &p);
        attach_number_tag(&mut mesh, num, false, scale);
        coupons.push(CalibrationCoupon {
            index: num,
            part_id: "18654".to_string(),
            label: format!(
                "Fit test: 18654 number {} (Pin holes {:+.3})",
                num, p.technic_pin_hole_offset_mm
            ),
            delta_mm: delta,
            stud_offset_mm: p.stud_offset_mm,
            underside_tube_offset_mm: p.underside_tube_offset_mm,
            enable_support: true,
            mesh,
        });
    }

    // 4. 5 x 43093 (Axles + Pins)
    for (i, &delta) in CALIBRATION_STEP_DELTAS_MM.iter().enumerate() {
        let num = i + 1;
        let mut p = base.clone();
        p.technic_axle_offset_mm += delta;
        p.technic_pin_offset_mm += delta;

        let mut mesh = apply_fit_profile(&raw_43093, &p);
        attach_number_tag(&mut mesh, num, false, scale);
        coupons.push(CalibrationCoupon {
            index: num,
            part_id: "43093".to_string(),
            label: format!(
                "Fit test: 43093 number {} (Axles {:+.3}, Pins {:+.3})",
                num, p.technic_axle_offset_mm, p.technic_pin_offset_mm
            ),
            delta_mm: delta,
            stud_offset_mm: p.stud_offset_mm,
            underside_tube_offset_mm: p.underside_tube_offset_mm,
            enable_support: false,
            mesh,
        });
    }

    coupons
}

fn load_calibration_raw(ldraw: &mut Option<&mut LDrawLibrary>, part_id: &str) -> TaggedMesh {
    if let Some(lib) = ldraw.as_deref_mut() {
        if let Ok(mesh) = lib.load_part_mesh(part_id) {
            if !mesh.is_empty() {
                return mesh;
            }
        }
    }
    generate_procedural_brick(part_id)
        .unwrap_or_else(|| panic!("Missing procedural fallback for calibration part {part_id}"))
}

fn rotate_mesh_x_pos90(mesh: &mut TaggedMesh) {
    for v in &mut mesh.vertices {
        *v = Vec3::new(v.x, -v.z, v.y);
    }
}

fn rotate_mesh_x_neg90(mesh: &mut TaggedMesh) {
    for v in &mut mesh.vertices {
        *v = Vec3::new(v.x, v.z, -v.y);
    }
}

fn rotate_mesh_y_pos90(mesh: &mut TaggedMesh) {
    for v in &mut mesh.vertices {
        *v = Vec3::new(-v.z, v.y, v.x);
    }
}

fn rotate_mesh_y_neg90(mesh: &mut TaggedMesh) {
    for v in &mut mesh.vertices {
        *v = Vec3::new(v.z, v.y, -v.x);
    }
}

fn rotate_mesh_x_180(mesh: &mut TaggedMesh) {
    for v in &mut mesh.vertices {
        *v = Vec3::new(v.x, -v.y, -v.z);
    }
}

fn avg_zone_centroid(mesh: &TaggedMesh, zone: FitZone) -> Option<Vec3> {
    let mut sum = Vec3::ZERO;
    let mut count = 0usize;
    for tri in &mesh.triangles {
        if tri.zone == zone {
            let a = mesh.vertices[tri.indices[0] as usize];
            let b = mesh.vertices[tri.indices[1] as usize];
            let c = mesh.vertices[tri.indices[2] as usize];
            sum += (a + b + c) / 3.0;
            count += 1;
        }
    }
    if count > 0 {
        Some(sum / count as f32)
    } else {
        None
    }
}

fn orient_bush_flat(mut mesh: TaggedMesh) -> TaggedMesh {
    let dims = mesh.dimensions();
    if dims.y < dims.x * 0.7 && dims.y < dims.z * 0.7 {
        rotate_mesh_x_pos90(&mut mesh);
    } else if dims.x < dims.y * 0.7 && dims.x < dims.z * 0.7 {
        rotate_mesh_y_pos90(&mut mesh);
    }
    mesh.center_on_build_plate();
    mesh
}

fn orient_pin_hole_vertical(mut mesh: TaggedMesh) -> TaggedMesh {
    let dims = mesh.dimensions();
    if dims.y > dims.z * 1.1 && dims.y >= dims.x {
        rotate_mesh_x_pos90(&mut mesh);
    } else if dims.x > dims.z * 1.1 && dims.x > dims.y {
        rotate_mesh_y_pos90(&mut mesh);
    }
    mesh.center_on_build_plate();
    mesh
}

fn orient_axle_pin_upright(mut mesh: TaggedMesh) -> TaggedMesh {
    let dims = mesh.dimensions();
    let axle_c = avg_zone_centroid(&mesh, FitZone::TechnicAxle);
    let pin_c = avg_zone_centroid(&mesh, FitZone::TechnicPin);

    if dims.x > dims.z * 1.2 && dims.x >= dims.y {
        let axle_pos = match (axle_c, pin_c) {
            (Some(a), Some(p)) => a.x >= p.x,
            (Some(a), None) => a.x >= 0.0,
            _ => true,
        };
        if axle_pos {
            rotate_mesh_y_pos90(&mut mesh);
        } else {
            rotate_mesh_y_neg90(&mut mesh);
        }
    } else if dims.y > dims.z * 1.2 && dims.y > dims.x {
        let axle_pos = match (axle_c, pin_c) {
            (Some(a), Some(p)) => a.y >= p.y,
            (Some(a), None) => a.y >= 0.0,
            _ => true,
        };
        if axle_pos {
            rotate_mesh_x_pos90(&mut mesh);
        } else {
            rotate_mesh_x_neg90(&mut mesh);
        }
    } else if let (Some(a), Some(p)) = (axle_c, pin_c) {
        if a.z < p.z {
            rotate_mesh_x_180(&mut mesh);
        }
    }

    mesh.center_on_build_plate();
    mesh
}

/// Attaches a watertight physical tab along the `-Y` edge with a raised 3D digit (`1..=5`).
fn attach_number_tag(mesh: &mut TaggedMesh, num: usize, is_plate_3020: bool, scale: f32) {
    let (min, max) = mesh.bounds();
    let tab_w = 7.6 * scale;
    let tab_exposed_d = 8.2 * scale;
    let tab_overlap = 1.0 * scale;
    let tab_h = 1.4 * scale;

    let tab_cx = if is_plate_3020 {
        min.x + 3.8 * scale
    } else {
        (min.x + max.x) * 0.5
    };

    let x0 = tab_cx - tab_w * 0.5;
    let x1 = tab_cx + tab_w * 0.5;
    let y0 = min.y - tab_exposed_d;
    let y1 = min.y + tab_overlap;
    add_box(mesh, x0, y0, 0.0, x1, y1, tab_h, FitZone::Neutral);

    // Raised 3D digit centered on the exposed portion of the tab
    let y_mid = (y0 + min.y) * 0.5;
    let z0 = 1.3 * scale;
    let z1 = 2.2 * scale;
    let hw = 2.2 * scale;
    let hh = 3.0 * scale;
    let st = 1.1 * scale;
    let hs = st * 0.5;

    let lx = tab_cx - hw;
    let rx = tab_cx + hw;
    let by = y_mid - hh;
    let ty = y_mid + hh;
    let my = y_mid;

    let mut stroke = |sx0: f32, sy0: f32, sx1: f32, sy1: f32| {
        add_box(mesh, sx0, sy0, z0, sx1, sy1, z1, FitZone::Neutral);
    };

    match num {
        1 => {
            stroke(tab_cx - hs, by, tab_cx + hs, ty);
            stroke(lx + 0.4 * scale, ty - 1.5 * scale, tab_cx + hs, ty);
            stroke(lx, by, rx, by + st);
        }
        2 => {
            stroke(lx, ty - st, rx, ty);
            stroke(rx - st, my - hs, rx, ty);
            stroke(lx, my - hs, rx, my + hs);
            stroke(lx, by, lx + st, my + hs);
            stroke(lx, by, rx, by + st);
        }
        3 => {
            stroke(lx, ty - st, rx, ty);
            stroke(rx - st, by, rx, ty);
            stroke(lx, my - hs, rx, my + hs);
            stroke(lx, by, rx, by + st);
        }
        4 => {
            stroke(lx, my - hs, lx + st, ty);
            stroke(lx, my - hs, rx, my + hs);
            stroke(rx - st, by, rx, ty);
        }
        5 => {
            stroke(lx, ty - st, rx, ty);
            stroke(lx, my - hs, lx + st, ty);
            stroke(lx, my - hs, rx, my + hs);
            stroke(rx - st, by, rx, my + hs);
            stroke(lx, by, rx, by + st);
        }
        _ => {}
    }

    mesh.center_on_build_plate();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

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

    #[test]
    fn generates_20_labeled_calibration_coupons_across_4_part_families() {
        let base = FitProfile::snapmaker_u1_pla_04();
        let coupons = generate_calibration_plate(&base, None);
        assert_eq!(coupons.len(), 20);

        let counts = |id: &str| coupons.iter().filter(|c| c.part_id == id).count();
        assert_eq!(counts("3020"), 5);
        assert_eq!(counts("32123"), 5);
        assert_eq!(counts("18654"), 5);
        assert_eq!(counts("43093"), 5);

        for c in &coupons {
            assert!(!c.mesh.is_empty());
            let (min, max) = c.mesh.bounds();
            assert!(min.z.abs() < 1e-3, "{} min.z={}", c.part_id, min.z);
            assert!(max.z > 2.1, "{} should include raised 3D number", c.part_id);
            let dims = c.mesh.dimensions();
            assert!(
                dims.y > 13.5,
                "{} depth={} should include 8.2mm front number tab",
                c.part_id,
                dims.y
            );
            assert_eq!(c.enable_support, c.part_id == "18654");
        }
    }

    #[test]
    fn ldraw_calibration_parts_parse_and_orient_upright_when_library_present() {
        let ldraw_dir = Path::new("../../data/ldraw");
        if !ldraw_dir.join("complete.zip").is_file() {
            return;
        }
        let mut lib = LDrawLibrary::open(ldraw_dir);
        let base = FitProfile::snapmaker_u1_pla_04();
        let coupons = generate_calibration_plate(&base, Some(&mut lib));
        assert_eq!(coupons.len(), 20);
        for c in &coupons {
            let dims = c.mesh.dimensions();
            assert!(dims.y > 13.5, "{} dims={:?}", c.label, dims);
            if c.part_id == "43093" {
                assert!(dims.z > 14.0, "43093 should stand upright: {:?}", dims);
                let axle_z = avg_zone_centroid(&c.mesh, FitZone::TechnicAxle).unwrap().z;
                let pin_z = avg_zone_centroid(&c.mesh, FitZone::TechnicPin).unwrap().z;
                assert!(
                    axle_z > pin_z,
                    "43093 cross-axle ({axle_z}) should be above pin ({pin_z})"
                );
            }
            if c.part_id == "32123" {
                assert!(dims.z < 6.0, "32123 should lie flat: {:?}", dims);
            }
        }
    }
}
