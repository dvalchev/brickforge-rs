use std::collections::{HashMap, HashSet};

use brick_core::{FitZone, TaggedMesh, Triangle};
use glam::{Vec2, Vec3};

#[derive(Debug, Clone, Default)]
pub struct MeshHealth {
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub degenerate_removed: usize,
    pub open_boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub is_watertight: bool,
}

/// Welds coincident vertices (within `weld_eps_mm`), strips degenerate zero-area and
/// duplicate triangles, caps closed open-boundary loops (such as LDraw stud bottoms and
/// underside tube openings) using 2D ear-clipping with matching winding, and computes
/// manifoldness/watertightness diagnostics.
pub fn repair_mesh(input: &TaggedMesh, weld_eps_mm: f32) -> (TaggedMesh, MeshHealth) {
    let inv_eps = 1.0 / weld_eps_mm.max(1e-5);
    let mut grid: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(input.vertices.len());
    let mut new_verts: Vec<Vec3> = Vec::with_capacity(input.vertices.len());
    let mut remap: Vec<u32> = Vec::with_capacity(input.vertices.len());

    for &v in &input.vertices {
        let key = (
            (v.x * inv_eps).round() as i64,
            (v.y * inv_eps).round() as i64,
            (v.z * inv_eps).round() as i64,
        );
        let idx = *grid.entry(key).or_insert_with(|| {
            let id = new_verts.len() as u32;
            new_verts.push(v);
            id
        });
        remap.push(idx);
    }

    let mut new_tris = Vec::with_capacity(input.triangles.len());
    let mut seen_tris: HashSet<[u32; 3]> = HashSet::with_capacity(input.triangles.len());
    let mut degenerate_removed = 0usize;

    for tri in &input.triangles {
        let a = remap[tri.indices[0] as usize];
        let b = remap[tri.indices[1] as usize];
        let c = remap[tri.indices[2] as usize];
        if a == b || b == c || c == a {
            degenerate_removed += 1;
            continue;
        }
        let va = new_verts[a as usize];
        let vb = new_verts[b as usize];
        let vc = new_verts[c as usize];
        let area2 = (vb - va).cross(vc - va).length_squared();
        if area2 < 1e-12 {
            degenerate_removed += 1;
            continue;
        }
        let mut sorted = [a, b, c];
        sorted.sort_unstable();
        if !seen_tris.insert(sorted) {
            degenerate_removed += 1;
            continue;
        }
        new_tris.push(Triangle {
            indices: [a, b, c],
            zone: tri.zone,
        });
    }

    // Close open boundary loops (e.g. LDraw open-bottomed studs & underside tubes)
    // so Snapmaker Orca / PrusaSlicer sees watertight, manifold shells.
    cap_open_boundary_loops(&mut new_verts, &mut new_tris, &mut seen_tris);

    // Recompute undirected edge incidence for final watertightness diagnostics
    let (open_boundary_edges, non_manifold_edges) = count_edge_defects(&new_tris);

    let health = MeshHealth {
        vertex_count: new_verts.len(),
        triangle_count: new_tris.len(),
        degenerate_removed,
        open_boundary_edges,
        non_manifold_edges,
        is_watertight: open_boundary_edges == 0 && non_manifold_edges == 0 && !new_tris.is_empty(),
    };

    (
        TaggedMesh {
            vertices: new_verts,
            triangles: new_tris,
        },
        health,
    )
}

fn count_edge_defects(tris: &[Triangle]) -> (usize, usize) {
    let mut edge_counts: HashMap<(u32, u32), u32> = HashMap::with_capacity(tris.len() * 2);
    for tri in tris {
        let [i0, i1, i2] = tri.indices;
        for (u, v) in [(i0, i1), (i1, i2), (i2, i0)] {
            let key = if u < v { (u, v) } else { (v, u) };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }

    let mut open_boundary_edges = 0usize;
    let mut non_manifold_edges = 0usize;
    for &count in edge_counts.values() {
        if count == 1 {
            open_boundary_edges += 1;
        } else if count > 2 {
            non_manifold_edges += 1;
        }
    }
    (open_boundary_edges, non_manifold_edges)
}

fn cap_open_boundary_loops(
    verts: &mut Vec<Vec3>,
    tris: &mut Vec<Triangle>,
    seen_tris: &mut HashSet<[u32; 3]>,
) {
    let mut edge_counts: HashMap<(u32, u32), u32> = HashMap::with_capacity(tris.len() * 2);
    for tri in tris.iter() {
        let [i0, i1, i2] = tri.indices;
        for (u, v) in [(i0, i1), (i1, i2), (i2, i0)] {
            let key = if u < v { (u, v) } else { (v, u) };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }

    // Collect directed half-edges (u -> v) that belong to open boundary edges (count == 1).
    // The closing cap must traverse each boundary edge in reverse (v -> u).
    let mut next_map: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut boundary_edges: Vec<(u32, u32)> = Vec::new();
    for tri in tris.iter() {
        let [i0, i1, i2] = tri.indices;
        for (u, v) in [(i0, i1), (i1, i2), (i2, i0)] {
            let key = if u < v { (u, v) } else { (v, u) };
            if edge_counts.get(&key).copied() == Some(1) {
                next_map.entry(u).or_default().push(v);
                boundary_edges.push((u, v));
            }
        }
    }

    if boundary_edges.is_empty() {
        return;
    }

    let mut existing_edges: HashSet<(u32, u32)> = edge_counts.keys().copied().collect();
    let mut used_edges: HashSet<(u32, u32)> = HashSet::with_capacity(boundary_edges.len());
    let mut cap_tris: Vec<Triangle> = Vec::new();

    for &(start_u, start_v) in &boundary_edges {
        if !used_edges.insert((start_u, start_v)) {
            continue;
        }

        let mut loop_verts: Vec<u32> = vec![start_u, start_v];
        let mut cur = start_v;
        let mut closed = false;

        while let Some(cands) = next_map.get(&cur) {
            let next = cands
                .iter()
                .copied()
                .find(|&w| !used_edges.contains(&(cur, w)));
            let Some(w) = next else {
                break;
            };
            used_edges.insert((cur, w));
            if w == start_u {
                closed = true;
                break;
            }
            if loop_verts.contains(&w) {
                // Pinch vertex: split off the closed sub-loop from w..end
                if let Some(pos) = loop_verts.iter().position(|&x| x == w) {
                    let sub_loop: Vec<u32> = loop_verts[pos..].to_vec();
                    triangulate_loop_reversed(
                        verts,
                        &sub_loop,
                        seen_tris,
                        &mut existing_edges,
                        &mut cap_tris,
                    );
                    loop_verts.truncate(pos + 1);
                }
            } else {
                loop_verts.push(w);
            }
            cur = w;
            if loop_verts.len() > 2048 {
                break;
            }
        }

        if closed && loop_verts.len() >= 3 {
            triangulate_loop_reversed(
                verts,
                &loop_verts,
                seen_tris,
                &mut existing_edges,
                &mut cap_tris,
            );
        }
    }

    tris.extend(cap_tris);
}

/// Triangulates a closed 3D boundary loop `orig_loop` (whose existing adjacent faces
/// traverse `v[i] -> v[i+1]`) into triangles traversing the reversed loop `v[i+1] -> v[i]`.
/// Uses 2D projected ear-clipping when every boundary edge is cleanly covered, and falls
/// back to a fresh-centroid triangle fan for folded/non-planar 3D loops so zero open edges remain.
fn triangulate_loop_reversed(
    verts: &mut Vec<Vec3>,
    orig_loop: &[u32],
    seen_tris: &mut HashSet<[u32; 3]>,
    existing_edges: &mut HashSet<(u32, u32)>,
    out: &mut Vec<Triangle>,
) {
    if orig_loop.len() < 3 {
        return;
    }

    // Reverse loop so every boundary edge (u -> v) gets paired with (v -> u)
    let reversed: Vec<u32> = orig_loop.iter().copied().rev().collect();

    if reversed.len() == 3 {
        let mut local = Vec::new();
        let mut local_seen = seen_tris.clone();
        push_cap_tri(verts, reversed[0], reversed[1], reversed[2], &mut local_seen, &mut local);
        if local.len() == 1 {
            *seen_tris = local_seen;
            out.extend(local);
            return;
        }
        emit_centroid_fan(verts, &reversed, out);
        return;
    }

    let mut poly = reversed.clone();
    let mut local_tris: Vec<Triangle> = Vec::with_capacity(poly.len());
    let mut local_seen = seen_tris.clone();
    let mut added_diagonals: Vec<(u32, u32)> = Vec::with_capacity(poly.len());

    // Compute Newell polygon normal to build a 2D projection basis
    let mut normal = Vec3::ZERO;
    for i in 0..poly.len() {
        let p0 = verts[poly[i] as usize];
        let p1 = verts[poly[(i + 1) % poly.len()] as usize];
        normal.x += (p0.y - p1.y) * (p0.z + p1.z);
        normal.y += (p0.z - p1.z) * (p0.x + p1.x);
        normal.z += (p0.x - p1.x) * (p0.y + p1.y);
    }
    let n = if normal.length_squared() > 1e-12 {
        normal.normalize()
    } else {
        Vec3::Z
    };
    let helper = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let tangent = n.cross(helper).normalize();
    let bitangent = n.cross(tangent).normalize();

    let project = |idx: u32| -> Vec2 {
        let p = verts[idx as usize];
        Vec2::new(p.dot(tangent), p.dot(bitangent))
    };

    // Determine signed 2D area to know CCW orientation
    let mut area2 = 0.0_f32;
    for i in 0..poly.len() {
        let a = project(poly[i]);
        let b = project(poly[(i + 1) % poly.len()]);
        area2 += a.x * b.y - b.x * a.y;
    }
    let ccw_sign = if area2 >= 0.0 { 1.0_f32 } else { -1.0_f32 };

    // Ear-clipping triangulation (O(k^2), k is typically 4..48)
    let mut guard = poly.len() * poly.len() + 16;
    while poly.len() > 3 && guard > 0 {
        guard -= 1;
        let m = poly.len();
        let mut clipped = false;

        for i in 0..m {
            let prev = poly[(i + m - 1) % m];
            let curr = poly[i];
            let next = poly[(i + 1) % m];

            let a = project(prev);
            let b = project(curr);
            let c = project(next);

            let cross = ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)) * ccw_sign;
            if cross <= 1e-9 {
                continue;
            }
            let area3d = (verts[curr as usize] - verts[prev as usize])
                .cross(verts[next as usize] - verts[prev as usize])
                .length_squared();
            if area3d < 1e-12 {
                continue;
            }

            let chord = if prev < next { (prev, next) } else { (next, prev) };
            if existing_edges.contains(&chord) || added_diagonals.contains(&chord) {
                continue;
            }

            // Ensure no other polygon vertex lies strictly inside triangle (a, b, c)
            let mut contains_other = false;
            for &other in &poly {
                if other == prev || other == curr || other == next {
                    continue;
                }
                let p = project(other);
                if point_in_tri_2d(p, a, b, c, ccw_sign) {
                    contains_other = true;
                    break;
                }
            }
            if contains_other {
                continue;
            }

            push_cap_tri(verts, prev, curr, next, &mut local_seen, &mut local_tris);
            added_diagonals.push(chord);
            poly.remove(i);
            clipped = true;
            break;
        }

        if !clipped {
            break;
        }
    }

    if poly.len() == 3 {
        push_cap_tri(verts, poly[0], poly[1], poly[2], &mut local_seen, &mut local_tris);
    }

    if local_tris.len() == reversed.len() - 2 {
        *seen_tris = local_seen;
        for d in added_diagonals {
            existing_edges.insert(d);
        }
        out.extend(local_tris);
    } else {
        // Folded / non-planar 3D boundary loop: close cleanly with a centroid fan
        emit_centroid_fan(verts, &reversed, out);
    }
}

fn emit_centroid_fan(verts: &mut Vec<Vec3>, reversed_loop: &[u32], out: &mut Vec<Triangle>) {
    let mut sum = Vec3::ZERO;
    for &idx in reversed_loop {
        sum += verts[idx as usize];
    }
    let center = sum / reversed_loop.len() as f32;
    let c_idx = verts.len() as u32;
    verts.push(center);
    let m = reversed_loop.len();
    for i in 0..m {
        let u = reversed_loop[i];
        let v = reversed_loop[(i + 1) % m];
        out.push(Triangle {
            indices: [c_idx, u, v],
            zone: FitZone::Neutral,
        });
    }
}

fn point_in_tri_2d(p: Vec2, a: Vec2, b: Vec2, c: Vec2, ccw_sign: f32) -> bool {
    let e0 = ((b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)) * ccw_sign;
    let e1 = ((c.x - b.x) * (p.y - b.y) - (c.y - b.y) * (p.x - b.x)) * ccw_sign;
    let e2 = ((a.x - c.x) * (p.y - c.y) - (a.y - c.y) * (p.x - c.x)) * ccw_sign;
    e0 >= -1e-7 && e1 >= -1e-7 && e2 >= -1e-7
}

fn push_cap_tri(
    verts: &[Vec3],
    a: u32,
    b: u32,
    c: u32,
    seen_tris: &mut HashSet<[u32; 3]>,
    out: &mut Vec<Triangle>,
) {
    if a == b || b == c || c == a {
        return;
    }
    let va = verts[a as usize];
    let vb = verts[b as usize];
    let vc = verts[c as usize];
    if (vb - va).cross(vc - va).length_squared() < 1e-12 {
        return;
    }
    let mut sorted = [a, b, c];
    sorted.sort_unstable();
    if seen_tris.insert(sorted) {
        out.push(Triangle {
            indices: [a, b, c],
            zone: FitZone::Neutral,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn repairs_open_cylinder_loop_to_watertight() {
        // Open-bottomed 16-sided cylinder (like an LDraw stud)
        let mut mesh = TaggedMesh::new();
        let segs = 16usize;
        let top_c = 0u32;
        mesh.vertices.push(Vec3::new(0.0, 0.0, 2.0));
        for i in 0..segs {
            let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
            mesh.vertices.push(Vec3::new(2.4 * a.cos(), 2.4 * a.sin(), 0.0));
            mesh.vertices.push(Vec3::new(2.4 * a.cos(), 2.4 * a.sin(), 2.0));
        }
        for i in 0..segs {
            let n = (i + 1) % segs;
            let b0 = 1 + (i * 2) as u32;
            let t0 = b0 + 1;
            let b1 = 1 + (n * 2) as u32;
            let t1 = b1 + 1;
            mesh.triangles.push(Triangle { indices: [b0, b1, t1], zone: FitZone::Stud });
            mesh.triangles.push(Triangle { indices: [b0, t1, t0], zone: FitZone::Stud });
            mesh.triangles.push(Triangle { indices: [top_c, t0, t1], zone: FitZone::Stud });
        }

        let (_repaired, health) = repair_mesh(&mesh, 1e-4);
        assert_eq!(health.open_boundary_edges, 0);
        assert_eq!(health.non_manifold_edges, 0);
        assert!(health.is_watertight);
    }

    #[test]
    fn ldraw_11203_and_3023_repair_to_zero_open_edges_when_library_present() {
        let ldraw_dir = Path::new("../../data/ldraw");
        if !ldraw_dir.join("complete.zip").is_file() {
            return;
        }
        let mut lib = brick_ldraw::LDrawLibrary::open(ldraw_dir);
        for part_id in ["3023", "11203", "3660"] {
            let raw = lib.load_part_mesh(part_id).unwrap();
            let (_repaired, health) = repair_mesh(&raw, 1e-4);
            assert_eq!(
                health.open_boundary_edges, 0,
                "part {part_id} still has {} open edges",
                health.open_boundary_edges
            );
            assert_eq!(
                health.non_manifold_edges, 0,
                "part {part_id} has {} non-manifold edges",
                health.non_manifold_edges
            );
            assert!(health.is_watertight, "part {part_id} should be watertight");
        }
    }
}
