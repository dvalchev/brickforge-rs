use std::f32::consts::TAU;

use brick_core::{FitZone, TaggedMesh, Triangle};
use glam::Vec3;

/// Standard LEGO geometry constants (nominal mm, exact LDraw dimensions).
const PITCH: f32 = 8.0;
const BRICK_H: f32 = 9.6;
const PLATE_H: f32 = 3.2;
const WALL: f32 = 1.5;
const ROOF: f32 = 1.0;
const STUD_R: f32 = 2.4; // 4.8 mm diameter
const STUD_H: f32 = 1.7;
const TUBE_OUTER_R: f32 = 3.255; // 6.51 mm OD
const TUBE_INNER_R: f32 = 2.4; // 4.8 mm ID
const SEGMENTS: usize = 48;

/// Generates exact, watertight, semantically-tagged procedural LEGO geometry for
/// common educational starter parts when the full LDraw `complete.zip` is not yet installed.
pub fn generate_procedural_brick(part_id: &str) -> Option<TaggedMesh> {
    match part_id {
        "3001" => Some(build_hollow_brick(4, 2, BRICK_H, true)),
        "3003" => Some(build_hollow_brick(2, 2, BRICK_H, true)),
        "3004" => Some(build_hollow_brick(2, 1, BRICK_H, true)),
        "3005" => Some(build_hollow_brick(1, 1, BRICK_H, true)),
        "3020" => Some(build_hollow_brick(4, 2, PLATE_H, true)),
        "3022" => Some(build_hollow_brick(2, 2, PLATE_H, true)),
        "3024" => Some(build_hollow_brick(1, 1, PLATE_H, true)),
        "3068b" => Some(build_hollow_brick(2, 2, PLATE_H, false)),
        "3039" => Some(build_hollow_brick(2, 2, BRICK_H, true)),
        "32524" => Some(build_technic_beam(7)),
        "3705" => Some(build_technic_axle(32.0)),
        "2780" => Some(build_technic_pin()),
        _ => None,
    }
}

/// Builds a watertight hollow brick or plate with outer walls, inner cavity walls,
/// top studs, and underside anti-stud tubes (when `studs_x >= 2 && studs_y >= 2`).
pub fn build_hollow_brick(studs_x: usize, studs_y: usize, height: f32, with_studs: bool) -> TaggedMesh {
    let mut mesh = TaggedMesh::new();
    let w = studs_x as f32 * PITCH;
    let d = studs_y as f32 * PITCH;
    let hx = w * 0.5;
    let hy = d * 0.5;
    let ix = (hx - WALL).max(0.5);
    let iy = (hy - WALL).max(0.5);
    let roof_z = (height - ROOF).max(0.8);

    // 1. Outer vertical walls (tagged OuterWall)
    // Front (-Y), Back (+Y), Left (-X), Right (+X)
    add_quad(
        &mut mesh,
        Vec3::new(-hx, -hy, 0.0),
        Vec3::new(hx, -hy, 0.0),
        Vec3::new(hx, -hy, height),
        Vec3::new(-hx, -hy, height),
        FitZone::OuterWall,
    );
    add_quad(
        &mut mesh,
        Vec3::new(hx, hy, 0.0),
        Vec3::new(-hx, hy, 0.0),
        Vec3::new(-hx, hy, height),
        Vec3::new(hx, hy, height),
        FitZone::OuterWall,
    );
    add_quad(
        &mut mesh,
        Vec3::new(-hx, hy, 0.0),
        Vec3::new(-hx, -hy, 0.0),
        Vec3::new(-hx, -hy, height),
        Vec3::new(-hx, hy, height),
        FitZone::OuterWall,
    );
    add_quad(
        &mut mesh,
        Vec3::new(hx, -hy, 0.0),
        Vec3::new(hx, hy, 0.0),
        Vec3::new(hx, hy, height),
        Vec3::new(hx, -hy, height),
        FitZone::OuterWall,
    );

    // 2. Top roof face (Neutral)
    add_quad(
        &mut mesh,
        Vec3::new(-hx, -hy, height),
        Vec3::new(hx, -hy, height),
        Vec3::new(hx, hy, height),
        Vec3::new(-hx, hy, height),
        FitZone::Neutral,
    );

    // 3. Inner cavity walls (facing inward toward cavity -> tagged InnerWall)
    add_quad(
        &mut mesh,
        Vec3::new(ix, -iy, 0.0),
        Vec3::new(-ix, -iy, 0.0),
        Vec3::new(-ix, -iy, roof_z),
        Vec3::new(ix, -iy, roof_z),
        FitZone::InnerWall,
    );
    add_quad(
        &mut mesh,
        Vec3::new(-ix, iy, 0.0),
        Vec3::new(ix, iy, 0.0),
        Vec3::new(ix, iy, roof_z),
        Vec3::new(-ix, iy, roof_z),
        FitZone::InnerWall,
    );
    add_quad(
        &mut mesh,
        Vec3::new(-ix, -iy, 0.0),
        Vec3::new(-ix, iy, 0.0),
        Vec3::new(-ix, iy, roof_z),
        Vec3::new(-ix, -iy, roof_z),
        FitZone::InnerWall,
    );
    add_quad(
        &mut mesh,
        Vec3::new(ix, iy, 0.0),
        Vec3::new(ix, -iy, 0.0),
        Vec3::new(ix, -iy, roof_z),
        Vec3::new(ix, iy, roof_z),
        FitZone::InnerWall,
    );

    // 4. Inner ceiling (facing downward into cavity)
    add_quad(
        &mut mesh,
        Vec3::new(-ix, hy - WALL, roof_z),
        Vec3::new(ix, hy - WALL, roof_z),
        Vec3::new(ix, -hy + WALL, roof_z),
        Vec3::new(-ix, -hy + WALL, roof_z),
        FitZone::Neutral,
    );

    // 5. Bottom rim (4 strips connecting outer bottom to inner cavity bottom, facing -Z)
    add_quad(
        &mut mesh,
        Vec3::new(-hx, -hy, 0.0),
        Vec3::new(-ix, -iy, 0.0),
        Vec3::new(ix, -iy, 0.0),
        Vec3::new(hx, -hy, 0.0),
        FitZone::Neutral,
    );
    add_quad(
        &mut mesh,
        Vec3::new(hx, hy, 0.0),
        Vec3::new(ix, iy, 0.0),
        Vec3::new(-ix, iy, 0.0),
        Vec3::new(-hx, hy, 0.0),
        FitZone::Neutral,
    );
    add_quad(
        &mut mesh,
        Vec3::new(-hx, hy, 0.0),
        Vec3::new(-ix, iy, 0.0),
        Vec3::new(-ix, -iy, 0.0),
        Vec3::new(-hx, -hy, 0.0),
        FitZone::Neutral,
    );
    add_quad(
        &mut mesh,
        Vec3::new(hx, -hy, 0.0),
        Vec3::new(ix, -iy, 0.0),
        Vec3::new(ix, iy, 0.0),
        Vec3::new(hx, hy, 0.0),
        FitZone::Neutral,
    );

    // 6. Top studs (tagged FitZone::Stud)
    if with_studs {
        for gx in 0..studs_x {
            for gy in 0..studs_y {
                let cx = -hx + (gx as f32 + 0.5) * PITCH;
                let cy = -hy + (gy as f32 + 0.5) * PITCH;
                add_closed_cylinder(&mut mesh, cx, cy, height, height + STUD_H, STUD_R, FitZone::Stud);
            }
        }
    }

    // 7. Underside anti-stud tubes (tagged FitZone::UndersideTube)
    if studs_x >= 2 && studs_y >= 2 {
        for tx in 1..studs_x {
            for ty in 1..studs_y {
                let cx = -hx + tx as f32 * PITCH;
                let cy = -hy + ty as f32 * PITCH;
                add_hollow_tube(
                    &mut mesh,
                    cx,
                    cy,
                    0.0,
                    roof_z,
                    TUBE_OUTER_R,
                    TUBE_INNER_R,
                    FitZone::UndersideTube,
                );
            }
        }
    }

    mesh
}

fn build_technic_beam(holes: usize) -> TaggedMesh {
    let mut mesh = TaggedMesh::new();
    let len = holes as f32 * PITCH;
    let w = 7.8;
    let h = 7.4;
    add_box(&mut mesh, -len * 0.5, -w * 0.5, 0.0, len * 0.5, w * 0.5, h, FitZone::OuterWall);
    // Represent pin-hole collars visually & semantically
    for i in 0..holes {
        let cx = -len * 0.5 + (i as f32 + 0.5) * PITCH;
        add_hollow_tube(&mut mesh, cx, 0.0, 0.0, h, 3.1, 2.4, FitZone::TechnicPinHole);
    }
    mesh
}

fn build_technic_axle(length_mm: f32) -> TaggedMesh {
    let mut mesh = TaggedMesh::new();
    // Cross-profile Technic axle (4.8 mm outer span, 1.8 mm vane thickness)
    let half_l = length_mm * 0.5;
    add_box(&mut mesh, -half_l, -2.4, 0.0, half_l, 2.4, 1.8, FitZone::TechnicAxle);
    add_box(&mut mesh, -half_l, -0.9, 0.0, half_l, 0.9, 4.8, FitZone::TechnicAxle);
    mesh
}

fn build_technic_pin() -> TaggedMesh {
    let mut mesh = TaggedMesh::new();
    add_closed_cylinder(&mut mesh, 0.0, 0.0, 0.0, 16.0, 2.4, FitZone::TechnicPin);
    add_closed_cylinder(&mut mesh, 0.0, 0.0, 7.5, 8.5, 2.9, FitZone::OuterWall);
    mesh
}

pub fn add_box(
    mesh: &mut TaggedMesh,
    x0: f32,
    y0: f32,
    z0: f32,
    x1: f32,
    y1: f32,
    z1: f32,
    zone: FitZone,
) {
    // Bottom (-Z)
    add_quad(
        mesh,
        Vec3::new(x0, y1, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x1, y0, z0),
        Vec3::new(x0, y0, z0),
        FitZone::Neutral,
    );
    // Top (+Z)
    add_quad(
        mesh,
        Vec3::new(x0, y0, z1),
        Vec3::new(x1, y0, z1),
        Vec3::new(x1, y1, z1),
        Vec3::new(x0, y1, z1),
        FitZone::Neutral,
    );
    // 4 sides
    add_quad(
        mesh,
        Vec3::new(x0, y0, z0),
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y0, z1),
        Vec3::new(x0, y0, z1),
        zone,
    );
    add_quad(
        mesh,
        Vec3::new(x1, y1, z0),
        Vec3::new(x0, y1, z0),
        Vec3::new(x0, y1, z1),
        Vec3::new(x1, y1, z1),
        zone,
    );
    add_quad(
        mesh,
        Vec3::new(x0, y1, z0),
        Vec3::new(x0, y0, z0),
        Vec3::new(x0, y0, z1),
        Vec3::new(x0, y1, z1),
        zone,
    );
    add_quad(
        mesh,
        Vec3::new(x1, y0, z0),
        Vec3::new(x1, y1, z0),
        Vec3::new(x1, y1, z1),
        Vec3::new(x1, y0, z1),
        zone,
    );
}

pub fn add_closed_cylinder(
    mesh: &mut TaggedMesh,
    cx: f32,
    cy: f32,
    z0: f32,
    z1: f32,
    radius: f32,
    side_zone: FitZone,
) {
    let top_center = push_v(mesh, Vec3::new(cx, cy, z1));
    let bot_center = push_v(mesh, Vec3::new(cx, cy, z0));

    let mut top_ring = Vec::with_capacity(SEGMENTS);
    let mut bot_ring = Vec::with_capacity(SEGMENTS);
    for i in 0..SEGMENTS {
        let a = (i as f32 / SEGMENTS as f32) * TAU;
        let x = cx + radius * a.cos();
        let y = cy + radius * a.sin();
        bot_ring.push(push_v(mesh, Vec3::new(x, y, z0)));
        top_ring.push(push_v(mesh, Vec3::new(x, y, z1)));
    }

    for i in 0..SEGMENTS {
        let next = (i + 1) % SEGMENTS;
        // Side quad
        mesh.triangles.push(Triangle {
            indices: [bot_ring[i], bot_ring[next], top_ring[next]],
            zone: side_zone,
        });
        mesh.triangles.push(Triangle {
            indices: [bot_ring[i], top_ring[next], top_ring[i]],
            zone: side_zone,
        });
        // Top cap
        mesh.triangles.push(Triangle {
            indices: [top_center, top_ring[i], top_ring[next]],
            zone: side_zone,
        });
        // Bottom cap
        mesh.triangles.push(Triangle {
            indices: [bot_center, bot_ring[next], bot_ring[i]],
            zone: FitZone::Neutral,
        });
    }
}

pub fn add_hollow_tube(
    mesh: &mut TaggedMesh,
    cx: f32,
    cy: f32,
    z0: f32,
    z1: f32,
    r_out: f32,
    r_in: f32,
    zone: FitZone,
) {
    let mut ob = Vec::with_capacity(SEGMENTS);
    let mut ot = Vec::with_capacity(SEGMENTS);
    let mut ib = Vec::with_capacity(SEGMENTS);
    let mut it = Vec::with_capacity(SEGMENTS);

    for i in 0..SEGMENTS {
        let a = (i as f32 / SEGMENTS as f32) * TAU;
        let (ca, sa) = (a.cos(), a.sin());
        ob.push(push_v(mesh, Vec3::new(cx + r_out * ca, cy + r_out * sa, z0)));
        ot.push(push_v(mesh, Vec3::new(cx + r_out * ca, cy + r_out * sa, z1)));
        ib.push(push_v(mesh, Vec3::new(cx + r_in * ca, cy + r_in * sa, z0)));
        it.push(push_v(mesh, Vec3::new(cx + r_in * ca, cy + r_in * sa, z1)));
    }

    for i in 0..SEGMENTS {
        let n = (i + 1) % SEGMENTS;
        // Outer wall
        mesh.triangles.push(Triangle { indices: [ob[i], ob[n], ot[n]], zone });
        mesh.triangles.push(Triangle { indices: [ob[i], ot[n], ot[i]], zone });
        // Inner wall (inward facing)
        mesh.triangles.push(Triangle { indices: [ib[n], ib[i], it[i]], zone });
        mesh.triangles.push(Triangle { indices: [ib[n], it[i], it[n]], zone });
        // Bottom ring (-Z)
        mesh.triangles.push(Triangle { indices: [ob[n], ob[i], ib[i]], zone: FitZone::Neutral });
        mesh.triangles.push(Triangle { indices: [ob[n], ib[i], ib[n]], zone: FitZone::Neutral });
        // Top ring (+Z)
        mesh.triangles.push(Triangle { indices: [ot[i], ot[n], it[n]], zone: FitZone::Neutral });
        mesh.triangles.push(Triangle { indices: [ot[i], it[n], it[i]], zone: FitZone::Neutral });
    }
}

fn push_v(mesh: &mut TaggedMesh, v: Vec3) -> u32 {
    let idx = mesh.vertices.len() as u32;
    mesh.vertices.push(v);
    idx
}

pub fn add_quad(mesh: &mut TaggedMesh, v0: Vec3, v1: Vec3, v2: Vec3, v3: Vec3, zone: FitZone) {
    let i0 = push_v(mesh, v0);
    let i1 = push_v(mesh, v1);
    let i2 = push_v(mesh, v2);
    let i3 = push_v(mesh, v3);
    mesh.triangles.push(Triangle {
        indices: [i0, i1, i2],
        zone,
    });
    mesh.triangles.push(Triangle {
        indices: [i0, i2, i3],
        zone,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brick_3001_exact_dimensions_and_zones() {
        let mut mesh = generate_procedural_brick("3001").unwrap();
        mesh.center_on_build_plate();
        let dims = mesh.dimensions();
        assert!((dims.x - 32.0).abs() < 1e-3, "width={}", dims.x);
        assert!((dims.y - 16.0).abs() < 1e-3, "depth={}", dims.y);
        assert!((dims.z - (BRICK_H + STUD_H)).abs() < 1e-3, "height={}", dims.z);
        let counts = mesh.zone_counts();
        assert!(counts[FitZone::Stud as usize] > 0);
        assert!(counts[FitZone::UndersideTube as usize] > 0);
        assert!(counts[FitZone::OuterWall as usize] > 0);
        assert!(counts[FitZone::InnerWall as usize] > 0);
    }
}
