use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use anyhow::{Context, Result};
use brick_core::{FitZone, TaggedMesh, Triangle};
use glam::Vec3;

/// Imports a user-supplied binary or ASCII `.stl` brick file and heuristically
/// classifies its faces into `FitZone`s (`Stud`, `OuterWall`, `InnerWall`, `Neutral`)
/// for the "Refit Custom STL" workflow.
pub fn import_and_classify_stl(path: &Path) -> Result<TaggedMesh> {
    let mut file = File::open(path)
        .with_context(|| format!("Failed to open STL file {}", path.display()))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;

    let mut mesh = if is_binary_stl(&bytes) {
        parse_binary_stl(&bytes)?
    } else {
        parse_ascii_stl(&bytes)?
    };

    mesh.center_on_build_plate();
    classify_stl_zones(&mut mesh);
    Ok(mesh)
}

fn is_binary_stl(bytes: &[u8]) -> bool {
    if bytes.len() < 84 {
        return false;
    }
    let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let expected = 84 + tri_count * 50;
    expected == bytes.len()
}

fn parse_binary_stl(bytes: &[u8]) -> Result<TaggedMesh> {
    let tri_count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let mut mesh = TaggedMesh::new();
    mesh.vertices.reserve(tri_count * 3);
    mesh.triangles.reserve(tri_count);

    for i in 0..tri_count {
        let off = 84 + i * 50;
        let read_v = |o: usize| -> Vec3 {
            let x = f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
            let y = f32::from_le_bytes(bytes[o + 4..o + 8].try_into().unwrap());
            let z = f32::from_le_bytes(bytes[o + 8..o + 12].try_into().unwrap());
            Vec3::new(x, y, z)
        };
        let base = mesh.vertices.len() as u32;
        mesh.vertices.push(read_v(off + 12));
        mesh.vertices.push(read_v(off + 24));
        mesh.vertices.push(read_v(off + 36));
        mesh.triangles.push(Triangle {
            indices: [base, base + 1, base + 2],
            zone: FitZone::Neutral,
        });
    }
    Ok(mesh)
}

fn parse_ascii_stl(bytes: &[u8]) -> Result<TaggedMesh> {
    let mut mesh = TaggedMesh::new();
    let reader = BufReader::new(bytes);
    let mut verts = Vec::with_capacity(3);

    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("vertex") {
            let nums: Vec<f32> = rest
                .split_whitespace()
                .filter_map(|t| t.parse::<f32>().ok())
                .collect();
            if nums.len() >= 3 {
                verts.push(Vec3::new(nums[0], nums[1], nums[2]));
                if verts.len() == 3 {
                    let base = mesh.vertices.len() as u32;
                    mesh.vertices.extend_from_slice(&verts);
                    mesh.triangles.push(Triangle {
                        indices: [base, base + 1, base + 2],
                        zone: FitZone::Neutral,
                    });
                    verts.clear();
                }
            }
        }
    }
    Ok(mesh)
}

fn classify_stl_zones(mesh: &mut TaggedMesh) {
    if mesh.is_empty() {
        return;
    }
    let (min, max) = mesh.bounds();
    let height = max.z - min.z;
    let stud_z_threshold = max.z - 1.9;
    let eps = 0.25;

    for tri in &mut mesh.triangles {
        let a = mesh.vertices[tri.indices[0] as usize];
        let b = mesh.vertices[tri.indices[1] as usize];
        let c = mesh.vertices[tri.indices[2] as usize];
        let n = (b - a).cross(c - a);
        let len = n.length();
        if len < 1e-8 {
            continue;
        }
        let normal = n / len;
        let centroid = (a + b + c) / 3.0;

        if height > 3.0 && centroid.z >= stud_z_threshold && normal.z.abs() < 0.5 {
            tri.zone = FitZone::Stud;
        } else if normal.z.abs() < 0.25 {
            let on_outer_x = (centroid.x - min.x).abs() < eps || (max.x - centroid.x).abs() < eps;
            let on_outer_y = (centroid.y - min.y).abs() < eps || (max.y - centroid.y).abs() < eps;
            if on_outer_x || on_outer_y {
                tri.zone = FitZone::OuterWall;
            } else {
                tri.zone = FitZone::InnerWall;
            }
        }
    }
}
