use std::collections::HashMap;

use brick_core::{TaggedMesh, Triangle};
use glam::Vec3;

#[derive(Debug, Clone, Default)]
pub struct MeshHealth {
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub degenerate_removed: usize,
    pub open_boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub is_watertight: bool,
}

/// Welds coincident vertices (within `weld_eps_mm`), strips degenerate zero-area
/// triangles, and computes manifoldness/watertightness diagnostics.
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
        new_tris.push(Triangle {
            indices: [a, b, c],
            zone: tri.zone,
        });
    }

    // Check undirected edge incidence for watertightness
    let mut edge_counts: HashMap<(u32, u32), u32> = HashMap::with_capacity(new_tris.len() * 2);
    for tri in &new_tris {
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
