use brick_core::{FitProfile, FitZone, TaggedMesh, Vec3Ext};
use glam::Vec3;

use crate::repair::repair_mesh;

/// Applies the 13-zone dimensional compensation profile, elephant-foot bottom bevel,
/// and uniform print scale to a semantically tagged mesh, returning a repaired mesh
/// centered at `Z = 0.0`.
pub fn apply_fit_profile(raw: &TaggedMesh, profile: &FitProfile) -> TaggedMesh {
    let (mut mesh, _) = repair_mesh(raw, 1e-4);
    if mesh.is_empty() {
        return mesh;
    }

    let n_verts = mesh.vertices.len();
    // Collect deduplicated (normal, offset_mm) face planes per vertex so 90-degree
    // brick corners get exact miter offsets instead of diluted area-averages.
    let mut vertex_planes: Vec<Vec<(Vec3, f32)>> = vec![Vec::new(); n_verts];

    for tri in &mesh.triangles {
        let offset_mm = profile.offset_for(tri.zone);
        if offset_mm.abs() < 1e-6 {
            continue;
        }

        let [i0, i1, i2] = tri.indices;
        let a = mesh.vertices[i0 as usize];
        let b = mesh.vertices[i1 as usize];
        let c = mesh.vertices[i2 as usize];
        let cross = (b - a).cross(c - a);
        let area2 = cross.length();
        if area2 < 1e-9 {
            continue;
        }
        let mut normal = cross / area2;

        // For cylindrical studs/tubes/walls/pins, restrict dimensional fit offsets
        // primarily to the horizontal XY plane so brick height (Z) stays exact!
        match tri.zone {
            FitZone::Stud
            | FitZone::UndersideTube
            | FitZone::InnerWall
            | FitZone::OuterWall
            | FitZone::TechnicPin
            | FitZone::TechnicPinHole => {
                if normal.z.abs() > 0.75 {
                    continue;
                }
                normal = Vec3::new(normal.x, normal.y, 0.0).safe_normalize();
            }
            _ => {}
        }

        for &idx in &[i0, i1, i2] {
            let planes = &mut vertex_planes[idx as usize];
            if !planes.iter().any(|(pn, _)| pn.dot(normal) > 0.98) {
                planes.push((normal, offset_mm));
            }
        }
    }

    for i in 0..n_verts {
        let planes = &vertex_planes[i];
        if planes.is_empty() {
            continue;
        }
        let sum_n: Vec3 = planes.iter().map(|(n, _)| *n).sum();
        if sum_n.length_squared() < 1e-8 {
            continue;
        }
        let avg_n = sum_n.normalize();
        let avg_off: f32 =
            planes.iter().map(|(_, o)| *o).sum::<f32>() / planes.len() as f32;
        let cos_theta = avg_n.dot(planes[0].0).abs().clamp(0.5, 1.0);
        mesh.vertices[i] += avg_n * (avg_off / cos_theta);
    }

    // Elephant's foot mitigation: gently pull outer-perimeter vertices at Z ≈ 0 inward
    if profile.elephant_foot_chamfer_mm > 1e-4 {
        let (min, max) = mesh.bounds();
        let center_x = (min.x + max.x) * 0.5;
        let center_y = (min.y + max.y) * 0.5;
        let chamfer = profile.elephant_foot_chamfer_mm;

        for v in &mut mesh.vertices {
            let z_from_bed = v.z - min.z;
            if z_from_bed <= chamfer {
                let factor = 1.0 - (z_from_bed / chamfer);
                let dx = v.x - center_x;
                let dy = v.y - center_y;
                let r = (dx * dx + dy * dy).sqrt();
                if r > 1.0 {
                    let pull = (chamfer * 0.65 * factor).min(0.25);
                    v.x -= (dx / r) * pull;
                    v.y -= (dy / r) * pull;
                }
            }
        }
    }

    // Uniform scale (supports 50% to 1000% giant bricks!)
    let scale = (profile.print_scale_percent / 100.0).clamp(0.25, 10.0);
    if (scale - 1.0).abs() > 1e-5 {
        for v in &mut mesh.vertices {
            *v *= scale;
        }
    }

    mesh.center_on_build_plate();
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_ldraw::generate_procedural_brick;

    #[test]
    fn negative_outer_wall_offset_shrinks_brick_width() {
        let raw = generate_procedural_brick("3001").unwrap();
        let raw_dims = raw.dimensions();

        let mut profile = FitProfile::nominal_zero();
        profile.outer_wall_offset_mm = -0.10;
        let fitted = apply_fit_profile(&raw, &profile);
        let fitted_dims = fitted.dimensions();

        assert!(
            (fitted_dims.x - (raw_dims.x - 0.20)).abs() < 0.02,
            "expected ~31.8mm, got {}",
            fitted_dims.x
        );
        assert!(
            (fitted_dims.z - raw_dims.z).abs() < 0.01,
            "height should remain exact: raw={} fitted={}",
            raw_dims.z,
            fitted_dims.z
        );
    }

    #[test]
    fn scale_200_percent_doubles_dimensions() {
        let raw = generate_procedural_brick("3003").unwrap();
        let mut profile = FitProfile::nominal_zero();
        profile.print_scale_percent = 200.0;
        let big = apply_fit_profile(&raw, &profile);
        assert!((big.dimensions().x - 32.0).abs() < 0.02);
    }
}
