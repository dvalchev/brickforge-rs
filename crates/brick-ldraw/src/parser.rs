use anyhow::{Context, Result};
use brick_core::{FitZone, TaggedMesh, Triangle};
use glam::{Mat4, Vec3, Vec4};

use crate::LDrawLibrary;

/// 1 LDraw Unit (LDU) = 0.4 mm (standard 20 LDU stud pitch = 8.0 mm).
pub const LDU_TO_MM: f32 = 0.4;

/// Parses an LDraw `.dat` file recursively, preserving BFC winding order, converting
/// LDU (`-Y` up) to millimeter 3D-printing coordinates (`+Z` up), and tagging every
/// triangle with its semantic `FitZone`.
pub fn parse_ldraw_part(lib: &mut LDrawLibrary, root_file: &str) -> Result<TaggedMesh> {
    let mut mesh = TaggedMesh::new();
    let initial_zone = classify_primitive_zone(root_file, FitZone::Neutral);
    parse_recursive(
        lib,
        root_file,
        Mat4::IDENTITY,
        false,
        initial_zone,
        0,
        &mut mesh,
    )?;

    classify_untagged_walls(&mut mesh);
    Ok(mesh)
}

fn parse_recursive(
    lib: &mut LDrawLibrary,
    filename: &str,
    transform: Mat4,
    invert_winding: bool,
    inherited_zone: FitZone,
    depth: usize,
    out: &mut TaggedMesh,
) -> Result<()> {
    if depth > 24 {
        return Ok(());
    }

    let text = lib
        .load_text(filename)
        .with_context(|| format!("LDraw file not found: {}", filename))?;

    let mut local_cw = false;
    let mut invert_next = false;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        match tokens[0] {
            "0" => {
                // BFC meta-commands
                if tokens.len() >= 3 && tokens[1].eq_ignore_ascii_case("BFC") {
                    for tok in &tokens[2..] {
                        if tok.eq_ignore_ascii_case("CW") {
                            local_cw = true;
                        } else if tok.eq_ignore_ascii_case("CCW") {
                            local_cw = false;
                        } else if tok.eq_ignore_ascii_case("INVERTNEXT") {
                            invert_next = true;
                        }
                    }
                }
            }
            "1" => {
                // Sub-file reference: 1 <color> x y z a b c d e f g h i <file>
                if tokens.len() < 15 {
                    invert_next = false;
                    continue;
                }
                let f = |i: usize| tokens[i].parse::<f32>().unwrap_or(0.0);
                let (x, y, z) = (f(2), f(3), f(4));
                let (a, b, c) = (f(5), f(6), f(7));
                let (d, e, f_val) = (f(8), f(9), f(10));
                let (g, h, i_val) = (f(11), f(12), f(13));
                let subfile = tokens[14..].join(" ");

                let sub_mat = Mat4::from_cols(
                    Vec4::new(a, d, g, 0.0),
                    Vec4::new(b, e, h, 0.0),
                    Vec4::new(c, f_val, i_val, 0.0),
                    Vec4::new(x, y, z, 1.0),
                );
                let combined = transform * sub_mat;
                let det_neg = sub_mat.determinant() < 0.0;
                let child_invert = invert_winding ^ invert_next ^ det_neg;
                let child_zone = classify_primitive_zone(&subfile, inherited_zone);

                let _ = parse_recursive(
                    lib,
                    &subfile,
                    combined,
                    child_invert,
                    child_zone,
                    depth + 1,
                    out,
                );
                invert_next = false;
            }
            "3" => {
                // Triangle: 3 <color> x1 y1 z1 x2 y2 z2 x3 y3 z3
                if tokens.len() >= 11 {
                    let v0 = parse_ldu_point(&tokens[2..5], transform);
                    let v1 = parse_ldu_point(&tokens[5..8], transform);
                    let v2 = parse_ldu_point(&tokens[8..11], transform);
                    push_triangle(out, v0, v1, v2, invert_winding ^ local_cw, inherited_zone);
                }
                invert_next = false;
            }
            "4" => {
                // Quad: 4 <color> x1 y1 z1 x2 y2 z2 x3 y3 z3 x4 y4 z4
                if tokens.len() >= 14 {
                    let v0 = parse_ldu_point(&tokens[2..5], transform);
                    let v1 = parse_ldu_point(&tokens[5..8], transform);
                    let v2 = parse_ldu_point(&tokens[8..11], transform);
                    let v3 = parse_ldu_point(&tokens[11..14], transform);
                    let flip = invert_winding ^ local_cw;
                    push_triangle(out, v0, v1, v2, flip, inherited_zone);
                    push_triangle(out, v0, v2, v3, flip, inherited_zone);
                }
                invert_next = false;
            }
            _ => {
                invert_next = false;
            }
        }
    }

    Ok(())
}

/// Transforms an LDraw point (`-Y` up, LDU) into 3D-printer coordinates (`+Z` up, mm).
fn parse_ldu_point(slice: &[&str], transform: Mat4) -> Vec3 {
    let x = slice[0].parse::<f32>().unwrap_or(0.0);
    let y = slice[1].parse::<f32>().unwrap_or(0.0);
    let z = slice[2].parse::<f32>().unwrap_or(0.0);
    let p = transform.transform_point3(Vec3::new(x, y, z));
    // LDraw (X right, -Y up, Z front) -> Printer (X right, Y depth, +Z up)
    // Right-handed rotation by +90 deg around X: (x, z, -y)
    Vec3::new(p.x * LDU_TO_MM, p.z * LDU_TO_MM, -p.y * LDU_TO_MM)
}

fn push_triangle(
    mesh: &mut TaggedMesh,
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    flip_winding: bool,
    zone: FitZone,
) {
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(v0);
    mesh.vertices.push(v1);
    mesh.vertices.push(v2);
    let indices = if flip_winding {
        [base, base + 2, base + 1]
    } else {
        [base, base + 1, base + 2]
    };
    mesh.triangles.push(Triangle { indices, zone });
}

/// Maps LDraw primitive filenames to semantic 3D-printing `FitZone`s.
pub fn classify_primitive_zone(subfile: &str, parent_zone: FitZone) -> FitZone {
    if parent_zone != FitZone::Neutral {
        return parent_zone;
    }
    let name = subfile
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .unwrap_or(subfile)
        .to_lowercase();

    if name.starts_with("stug")
        || name.starts_with("stud3")
        || name.starts_with("stud4")
        || name.contains("tube")
    {
        return FitZone::UndersideTube;
    }
    if name.starts_with("stud") {
        return FitZone::Stud;
    }
    if name.contains("axlehol")
        || name.contains("axleh")
        || (name.contains("axl") && name.contains("hol"))
    {
        return FitZone::TechnicAxleHole;
    }
    if name.starts_with("axle") || name.contains("axle") {
        return FitZone::TechnicAxle;
    }
    if name.contains("peghole") || name.contains("connhol") || name.contains("pinhole") {
        return FitZone::TechnicPinHole;
    }
    if name.starts_with("pegs")
        || name.starts_with("confric")
        || name.contains("connect")
        || name.contains("pin")
    {
        return FitZone::TechnicPin;
    }
    if name.starts_with("bar") {
        return FitZone::Bar;
    }
    if name.contains("clip") {
        return FitZone::Clip;
    }
    if name.contains("ball") {
        return FitZone::BallJoint;
    }
    if name.contains("hinge") {
        return FitZone::Hinge;
    }
    FitZone::Neutral
}

/// Post-pass that tags untagged vertical perimeter walls as `OuterWall` vs `InnerWall`,
/// and underside cylindrical elements as `UndersideTube`.
fn classify_untagged_walls(mesh: &mut TaggedMesh) {
    if mesh.is_empty() {
        return;
    }
    let (min, max) = mesh.bounds();
    let eps = 0.25; // mm tolerance for outer bounding faces

    for tri in &mut mesh.triangles {
        if tri.zone != FitZone::Neutral {
            continue;
        }
        let a = mesh.vertices[tri.indices[0] as usize];
        let b = mesh.vertices[tri.indices[1] as usize];
        let c = mesh.vertices[tri.indices[2] as usize];
        let normal = (b - a).cross(c - a);
        let len = normal.length();
        if len < 1e-8 {
            continue;
        }
        let n = normal / len;
        let centroid = (a + b + c) / 3.0;

        // Nearly vertical wall face
        if n.z.abs() < 0.25 {
            let on_outer_x = (centroid.x - min.x).abs() < eps || (max.x - centroid.x).abs() < eps;
            let on_outer_y = (centroid.y - min.y).abs() < eps || (max.y - centroid.y).abs() < eps;
            if on_outer_x || on_outer_y {
                tri.zone = FitZone::OuterWall;
            } else if centroid.z < (min.z + (max.z - min.z) * 0.85) {
                tri.zone = FitZone::InnerWall;
            }
        }
    }
}
