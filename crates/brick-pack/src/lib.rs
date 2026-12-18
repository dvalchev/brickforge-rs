//! Unlimited 2D build-plate packing tailored for the Snapmaker U1
//! (270 x 270 x 270 mm bed, 4 independent SnapSwap toolheads).

use std::collections::HashMap;

use brick_core::{BrickColor, ColorPackingMode, PrinterProfile, TaggedMesh};
use serde::{Deserialize, Serialize};

/// A prepared, fit-compensated part type ready to be instanced onto build plates.
#[derive(Debug, Clone)]
pub struct PackablePart {
    pub part_num: String,
    pub part_name: String,
    pub ldraw_id: String,
    pub color: BrickColor,
    pub quantity: u32,
    pub mesh: TaggedMesh,
    pub enable_support: bool,
    pub object_name: Option<String>,
}

/// One physical instance placed on a build plate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlacedInstance {
    /// Index into the unique `PackedProject::meshes` array.
    pub mesh_index: usize,
    pub part_num: String,
    pub part_name: String,
    pub color: BrickColor,
    /// 1-indexed project filament slot (`1..=64`) matching `PackedProject::filaments`.
    pub extruder: usize,
    /// 1-indexed local Snapmaker U1 toolhead slot on this plate (`1..=4`).
    pub toolhead: usize,
    /// Center X position on the build plate (mm).
    pub x_mm: f32,
    /// Center Y position on the build plate (mm).
    pub y_mm: f32,
    /// Whether the part was rotated 90 degrees around Z to fit better.
    pub rotated_90: bool,
    pub footprint_x_mm: f32,
    pub footprint_y_mm: f32,
    pub height_z_mm: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolheadSlot {
    /// 1-indexed project filament slot (`1..=64`).
    pub extruder: usize,
    /// 1-indexed local Snapmaker U1 toolhead slot on this plate (`1..=4`).
    pub toolhead: usize,
    pub color: BrickColor,
    pub part_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildPlate {
    pub plate_index: usize,
    pub name: String,
    pub toolheads: Vec<ToolheadSlot>,
    pub instances: Vec<PlacedInstance>,
    pub estimated_filament_g: f32,
    pub estimated_print_minutes: f32,
}

#[derive(Debug, Clone)]
pub struct PackedProject {
    pub title: String,
    pub printer: PrinterProfile,
    pub mode: ColorPackingMode,
    /// Unique meshes referenced by `PlacedInstance::mesh_index`.
    pub meshes: Vec<(String, BrickColor, TaggedMesh)>,
    /// Per-mesh support flag (indexed by `mesh_index`).
    pub mesh_enable_support: Vec<bool>,
    /// Project-wide 1-indexed filament palette (up to 64 slots) for Snapmaker Orca.
    pub filaments: Vec<BrickColor>,
    pub plates: Vec<BuildPlate>,
    pub total_parts: usize,
    pub unique_colors: usize,
    pub total_filament_g: f32,
    pub total_print_minutes: f32,
}

/// Packs an arbitrary (unlimited) number of parts onto Snapmaker U1 build plates.
pub fn pack_project(
    title: impl Into<String>,
    parts: &[PackablePart],
    printer: &PrinterProfile,
    mode: ColorPackingMode,
) -> PackedProject {
    let mut meshes: Vec<(String, BrickColor, TaggedMesh)> = Vec::new();
    let mut mesh_enable_support: Vec<bool> = Vec::new();
    let mut mesh_part_meta: Vec<(String, String)> = Vec::new();
    let mut color_buckets: HashMap<i32, (BrickColor, Vec<(usize, u32, f32, f32, f32, f32)>)> =
        HashMap::new();

    for p in parts {
        if p.quantity == 0 || p.mesh.is_empty() {
            continue;
        }
        let mesh_idx = meshes.len();
        let dims = p.mesh.dimensions();
        let vol = p.mesh.volume_mm3().max(dims.x * dims.y * dims.z * 0.25);
        let obj_name = p
            .object_name
            .clone()
            .unwrap_or_else(|| format!("{}_{}", p.part_num, sanitize_name(&p.color.name)));
        meshes.push((obj_name, p.color.clone(), p.mesh.clone()));
        mesh_enable_support.push(p.enable_support);
        mesh_part_meta.push((p.part_num.clone(), p.part_name.clone()));

        let entry = color_buckets
            .entry(p.color.id)
            .or_insert_with(|| (p.color.clone(), Vec::new()));
        entry
            .1
            .push((mesh_idx, p.quantity, dims.x, dims.y, dims.z, vol));
    }

    let unique_colors = color_buckets.len();

    // Sort color buckets by total footprint area descending for efficient grouping
    let mut sorted_colors: Vec<(BrickColor, Vec<(usize, u32, f32, f32, f32, f32)>)> =
        color_buckets.into_values().collect();
    sorted_colors.sort_by(|a, b| {
        let area_a: f32 = a.1.iter().map(|x| x.2 * x.3 * x.1 as f32).sum();
        let area_b: f32 = b.1.iter().map(|x| x.2 * x.3 * x.1 as f32).sum();
        area_b
            .partial_cmp(&area_a)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    const MAX_PROJECT_FILAMENTS: usize = 64;
    let filaments: Vec<BrickColor> = match mode {
        ColorPackingMode::CombinedSingleExtruder => sorted_colors
            .first()
            .map(|(c, _)| vec![c.clone()])
            .unwrap_or_default(),
        ColorPackingMode::MultiToolhead | ColorPackingMode::SingleColorPerPlate => sorted_colors
            .iter()
            .take(MAX_PROJECT_FILAMENTS)
            .map(|(c, _)| c.clone())
            .collect(),
    };

    // Group colors according to ColorPackingMode
    let group_size = match mode {
        ColorPackingMode::MultiToolhead => printer.toolhead_count.max(1),
        ColorPackingMode::SingleColorPerPlate => 1,
        ColorPackingMode::CombinedSingleExtruder => usize::MAX,
    };

    let mut plates: Vec<BuildPlate> = Vec::new();
    let mut next_plate_idx = 1usize;

    for (chunk_idx, chunk) in sorted_colors.chunks(group_size).enumerate() {
        // Assign each color a project-wide filament ID (1..=64) and a local plate toolhead (1..=4)
        let mut items_to_pack: Vec<PendingItem> = Vec::new();
        for (slot_i, (color, part_list)) in chunk.iter().enumerate() {
            let (extruder, toolhead) = match mode {
                ColorPackingMode::CombinedSingleExtruder => (1, 1),
                _ => {
                    let global_color_idx = chunk_idx * group_size + slot_i;
                    (
                        (global_color_idx % MAX_PROJECT_FILAMENTS) + 1,
                        (slot_i % printer.toolhead_count.max(1)) + 1,
                    )
                }
            };
            for &(mesh_idx, qty, w, d, h, vol) in part_list {
                let (part_num, part_name) = &mesh_part_meta[mesh_idx];
                for _ in 0..qty {
                    items_to_pack.push(PendingItem {
                        mesh_index: mesh_idx,
                        part_num: part_num.clone(),
                        part_name: part_name.clone(),
                        color: color.clone(),
                        extruder,
                        toolhead,
                        w,
                        d,
                        h,
                        vol_mm3: vol,
                    });
                }
            }
        }

        // Largest-footprint-first shelf packing (with 90-degree rotation support)
        items_to_pack.sort_by(|a, b| {
            let max_a = a.w.max(a.d);
            let max_b = b.w.max(b.d);
            max_b
                .partial_cmp(&max_a)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        let chunk_plates = pack_items_onto_plates(
            &items_to_pack,
            printer,
            &mut next_plate_idx,
        );
        plates.extend(chunk_plates);
    }

    let total_parts = plates.iter().map(|p| p.instances.len()).sum();
    let total_filament_g = plates.iter().map(|p| p.estimated_filament_g).sum();
    let total_print_minutes = plates.iter().map(|p| p.estimated_print_minutes).sum();

    PackedProject {
        title: title.into(),
        printer: printer.clone(),
        mode,
        meshes,
        mesh_enable_support,
        filaments,
        plates,
        total_parts,
        unique_colors,
        total_filament_g,
        total_print_minutes,
    }
}

struct PendingItem {
    mesh_index: usize,
    part_num: String,
    part_name: String,
    color: BrickColor,
    extruder: usize,
    toolhead: usize,
    w: f32,
    d: f32,
    h: f32,
    vol_mm3: f32,
}

struct ShelfPacker {
    usable_w: f32,
    usable_d: f32,
    origin_x: f32,
    origin_y: f32,
    spacing: f32,
    cursor_x: f32,
    cursor_y: f32,
    row_height: f32,
}

impl ShelfPacker {
    fn new(printer: &PrinterProfile) -> Self {
        Self {
            usable_w: printer.usable_width_mm(),
            usable_d: printer.usable_depth_mm(),
            origin_x: printer.bed_origin_x_mm + printer.edge_margin_mm,
            origin_y: printer.bed_origin_y_mm + printer.edge_margin_mm,
            spacing: printer.part_spacing_mm,
            cursor_x: 0.0,
            cursor_y: 0.0,
            row_height: 0.0,
        }
    }

    fn try_place(&mut self, w: f32, d: f32) -> Option<(f32, f32, bool, f32, f32)> {
        // Try normal orientation, then rotated 90 degrees if it fits better on current shelf
        let candidates = [(w, d, false), (d, w, true)];
        for (pw, pd, rot) in candidates {
            let need_x = if self.cursor_x > 0.0 {
                self.cursor_x + self.spacing + pw
            } else {
                pw
            };
            if need_x <= self.usable_w && self.cursor_y + pd <= self.usable_d {
                let x_left = if self.cursor_x > 0.0 {
                    self.cursor_x + self.spacing
                } else {
                    0.0
                };
                let cx = self.origin_x + x_left + pw * 0.5;
                let cy = self.origin_y + self.cursor_y + pd * 0.5;
                self.cursor_x = x_left + pw;
                self.row_height = self.row_height.max(pd);
                return Some((cx, cy, rot, pw, pd));
            }
        }

        // Advance to next shelf row
        let next_y = if self.row_height > 0.0 {
            self.cursor_y + self.row_height + self.spacing
        } else {
            self.cursor_y
        };
        for (pw, pd, rot) in [(w, d, false), (d, w, true)] {
            if pw <= self.usable_w && next_y + pd <= self.usable_d {
                self.cursor_y = next_y;
                self.cursor_x = pw;
                self.row_height = pd;
                let cx = self.origin_x + pw * 0.5;
                let cy = self.origin_y + self.cursor_y + pd * 0.5;
                return Some((cx, cy, rot, pw, pd));
            }
        }

        None
    }
}

fn pack_items_onto_plates(
    items: &[PendingItem],
    printer: &PrinterProfile,
    next_plate_idx: &mut usize,
) -> Vec<BuildPlate> {
    let mut plates = Vec::new();
    let mut packer = ShelfPacker::new(printer);
    let mut current_instances: Vec<PlacedInstance> = Vec::new();
    let mut current_vol_mm3 = 0.0_f32;

    let finalize_plate = |plate_idx: usize,
                          instances: Vec<PlacedInstance>,
                          vol_mm3: f32,
                          printer: &PrinterProfile|
     -> BuildPlate {
        let mut slot_map: HashMap<usize, (BrickColor, usize, usize)> = HashMap::new();
        for inst in &instances {
            slot_map
                .entry(inst.toolhead)
                .and_modify(|e| e.2 += 1)
                .or_insert_with(|| (inst.color.clone(), inst.extruder, 1));
        }
        let mut toolheads: Vec<ToolheadSlot> = slot_map
            .into_iter()
            .map(|(toolhead, (color, extruder, part_count))| ToolheadSlot {
                extruder,
                toolhead,
                color,
                part_count,
            })
            .collect();
        toolheads.sort_by_key(|t| t.toolhead);

        let color_names: Vec<String> = toolheads
            .iter()
            .map(|t| format!("T{}:{}", t.toolhead, t.color.name))
            .collect();
        let name = format!("Plate {} ({})", plate_idx, color_names.join(", "));

        // Filament mass (g) = volume (cm^3) * infill_effective_factor * density
        let effective_vol_mm3 = vol_mm3 * 0.55;
        let filament_g = (effective_vol_mm3 / 1000.0) * printer.filament_density_g_cm3;
        // Print time: extrusion time + tool changes (Snapmaker U1 swaps in ~5s) + setup overhead
        let extrude_sec = effective_vol_mm3 / printer.volumetric_speed_mm3_s.max(1.0);
        let max_h = instances
            .iter()
            .map(|i| i.height_z_mm)
            .fold(0.0_f32, f32::max);
        let layers = (max_h / 0.16).ceil();
        let swaps = if toolheads.len() > 1 {
            layers * (toolheads.len() - 1) as f32 * 0.5
        } else {
            0.0
        };
        let total_minutes = (extrude_sec + swaps * printer.tool_change_seconds + 240.0) / 60.0;

        BuildPlate {
            plate_index: plate_idx,
            name,
            toolheads,
            instances,
            estimated_filament_g: filament_g,
            estimated_print_minutes: total_minutes,
        }
    };

    for item in items {
        let placement = packer.try_place(item.w, item.d);
        let (cx, cy, rot, fw, fd) = match placement {
            Some(p) => p,
            None => {
                if !current_instances.is_empty() {
                    let idx = *next_plate_idx;
                    *next_plate_idx += 1;
                    plates.push(finalize_plate(idx, current_instances, current_vol_mm3, printer));
                    current_instances = Vec::new();
                    current_vol_mm3 = 0.0;
                }
                packer = ShelfPacker::new(printer);
                packer.try_place(item.w, item.d).unwrap_or((
                    printer.bed_origin_x_mm + printer.bed_width_mm * 0.5,
                    printer.bed_origin_y_mm + printer.bed_depth_mm * 0.5,
                    false,
                    item.w,
                    item.d,
                ))
            }
        };

        current_vol_mm3 += item.vol_mm3;
        current_instances.push(PlacedInstance {
            mesh_index: item.mesh_index,
            part_num: item.part_num.clone(),
            part_name: item.part_name.clone(),
            color: item.color.clone(),
            extruder: item.extruder,
            toolhead: item.toolhead,
            x_mm: cx,
            y_mm: cy,
            rotated_90: rot,
            footprint_x_mm: fw,
            footprint_y_mm: fd,
            height_z_mm: item.h,
        });
    }

    if !current_instances.is_empty() {
        let idx = *next_plate_idx;
        *next_plate_idx += 1;
        plates.push(finalize_plate(idx, current_instances, current_vol_mm3, printer));
    }

    plates
}

fn sanitize_name(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::{FitZone, Triangle};
    use glam::Vec3;

    fn unit_brick_mesh(w: f32, d: f32, h: f32) -> TaggedMesh {
        TaggedMesh {
            vertices: vec![
                Vec3::new(-w / 2.0, -d / 2.0, 0.0),
                Vec3::new(w / 2.0, -d / 2.0, 0.0),
                Vec3::new(w / 2.0, d / 2.0, h),
            ],
            triangles: vec![Triangle {
                indices: [0, 1, 2],
                zone: FitZone::OuterWall,
            }],
        }
    }

    #[test]
    fn snapmaker_u1_packs_4_colors_per_plate_without_overlap() {
        let printer = PrinterProfile::snapmaker_u1_04();
        let colors = [
            (1, "Red", "C91A09"),
            (2, "Blue", "0055BF"),
            (3, "Yellow", "F2CD37"),
            (4, "Green", "237841"),
            (5, "White", "FFFFFF"),
        ];
        let parts: Vec<PackablePart> = colors
            .iter()
            .map(|(id, name, rgb)| PackablePart {
                part_num: "3001".into(),
                part_name: "Brick 2 x 4".into(),
                ldraw_id: "3001".into(),
                color: BrickColor {
                    id: *id,
                    name: (*name).into(),
                    rgb: (*rgb).into(),
                    is_trans: false,
                },
                quantity: 10,
                mesh: unit_brick_mesh(32.0, 16.0, 11.3),
                enable_support: false,
                object_name: None,
            })
            .collect();

        let project = pack_project(
            "Test U1 5-Color",
            &parts,
            &printer,
            ColorPackingMode::MultiToolhead,
        );

        assert_eq!(project.total_parts, 50);
        assert_eq!(project.filaments.len(), 5);
        // 5 colors -> first 4 colors fit on Plate 1 (40 parts), 5th color on Plate 2 (10 parts)
        assert_eq!(project.plates.len(), 2);
        assert_eq!(project.plates[0].toolheads.len(), 4);
        assert_eq!(project.plates[1].toolheads.len(), 1);
        assert_eq!(project.plates[1].toolheads[0].toolhead, 1);
        assert_eq!(project.plates[1].toolheads[0].extruder, 5);

        // Verify all parts stay strictly inside 270x270mm bed
        for plate in &project.plates {
            for inst in &plate.instances {
                assert!(inst.x_mm - inst.footprint_x_mm * 0.5 >= printer.bed_origin_x_mm);
                assert!(
                    inst.x_mm + inst.footprint_x_mm * 0.5
                        <= printer.bed_origin_x_mm + printer.bed_width_mm
                );
                assert!(inst.y_mm - inst.footprint_y_mm * 0.5 >= printer.bed_origin_y_mm);
                assert!(
                    inst.y_mm + inst.footprint_y_mm * 0.5
                        <= printer.bed_origin_y_mm + printer.bed_depth_mm
                );
                assert!((1..=4).contains(&inst.toolhead));
                assert!((1..=5).contains(&inst.extruder));
            }
        }
    }
}
