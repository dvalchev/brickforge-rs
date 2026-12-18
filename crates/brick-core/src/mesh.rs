use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::FitZone;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Triangle {
    pub indices: [u32; 3],
    pub zone: FitZone,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaggedMesh {
    pub vertices: Vec<Vec3>,
    pub triangles: Vec<Triangle>,
}

impl TaggedMesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty() || self.triangles.is_empty()
    }

    /// Axis-aligned bounding box `(min, max)` in mm.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        if self.vertices.is_empty() {
            return (Vec3::ZERO, Vec3::ZERO);
        }
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for &v in &self.vertices {
            min = min.min(v);
            max = max.max(v);
        }
        (min, max)
    }

    /// Dimensions `(width_x, depth_y, height_z)` in mm.
    pub fn dimensions(&self) -> Vec3 {
        let (min, max) = self.bounds();
        max - min
    }

    /// Translates the mesh so X/Y are centered at 0 and the lowest Z sits on `Z = 0.0`.
    pub fn center_on_build_plate(&mut self) {
        if self.vertices.is_empty() {
            return;
        }
        let (min, max) = self.bounds();
        let center_xy = Vec3::new((min.x + max.x) * 0.5, (min.y + max.y) * 0.5, min.z);
        for v in &mut self.vertices {
            *v -= center_xy;
        }
    }

    /// Estimates signed volume (mm^3) using the divergence theorem.
    pub fn volume_mm3(&self) -> f32 {
        let mut vol6 = 0.0_f64;
        for tri in &self.triangles {
            let a = self.vertices[tri.indices[0] as usize].as_dvec3();
            let b = self.vertices[tri.indices[1] as usize].as_dvec3();
            let c = self.vertices[tri.indices[2] as usize].as_dvec3();
            vol6 += a.dot(b.cross(c));
        }
        (vol6.abs() / 6.0) as f32
    }

    /// Counts how many triangles belong to each FitZone.
    pub fn zone_counts(&self) -> [usize; 13] {
        let mut counts = [0usize; 13];
        for tri in &self.triangles {
            counts[tri.zone as usize] += 1;
        }
        counts
    }
}

pub trait Vec3Ext {
    fn safe_normalize(self) -> Vec3;
}

impl Vec3Ext for Vec3 {
    fn safe_normalize(self) -> Vec3 {
        let len = self.length();
        if len > 1e-8 {
            self / len
        } else {
            Vec3::Z
        }
    }
}
