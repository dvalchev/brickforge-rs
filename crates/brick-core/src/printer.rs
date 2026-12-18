use serde::{Deserialize, Serialize};

/// How colors are arranged onto build plates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorPackingMode {
    /// Snapmaker U1 multi-toolhead mode: up to `toolhead_count` (4) colors per plate,
    /// mapping each color to an independent physical extruder (1..=4) in Snapmaker Orca.
    MultiToolhead,
    /// Classic 1 color per plate (minimal tool changes or single-spool workflows).
    SingleColorPerPlate,
    /// Pack all parts together regardless of color (for painting or single-color draft prints).
    CombinedSingleExtruder,
}

/// Target 3D printer specification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterProfile {
    pub id: String,
    pub display_name: String,
    pub orca_printer_model: String,
    pub orca_profile_name: String,
    /// Usable build plate width (X) in mm.
    pub bed_width_mm: f32,
    /// Usable build plate depth (Y) in mm.
    pub bed_depth_mm: f32,
    /// Usable build height (Z) in mm.
    pub bed_height_mm: f32,
    /// Bed coordinate origin offset (Snapmaker U1 printable_area starts at 0.5, 1.0).
    pub bed_origin_x_mm: f32,
    pub bed_origin_y_mm: f32,
    /// Safety margin from bed edge in mm.
    pub edge_margin_mm: f32,
    /// Minimum spacing between adjacent packed parts in mm.
    pub part_spacing_mm: f32,
    /// Number of independent toolheads / extruders (4 for Snapmaker U1).
    pub toolhead_count: usize,
    /// Nozzle diameter in mm (0.4 or 0.2).
    pub nozzle_diameter_mm: f32,
    /// Estimated filament density (g/cm^3) for PLA.
    pub filament_density_g_cm3: f32,
    /// Estimated volumetric throughput (mm^3/s) for print time estimates.
    pub volumetric_speed_mm3_s: f32,
    /// Toolhead swap duration in seconds (Snapmaker U1 SnapSwap = ~5s).
    pub tool_change_seconds: f32,
}

impl Default for PrinterProfile {
    fn default() -> Self {
        Self::snapmaker_u1_04()
    }
}

impl PrinterProfile {
    /// Official Snapmaker U1 (0.4 mm hardened steel nozzles, 4 SnapSwap toolheads, 270x270x270 mm).
    pub fn snapmaker_u1_04() -> Self {
        Self {
            id: "snapmaker_u1_04".to_string(),
            display_name: "Snapmaker U1 (0.4 mm, 4 Toolheads)".to_string(),
            orca_printer_model: "Snapmaker U1".to_string(),
            orca_profile_name: "Snapmaker U1 (0.4 nozzle)".to_string(),
            bed_width_mm: 270.0,
            bed_depth_mm: 270.0,
            bed_height_mm: 270.0,
            bed_origin_x_mm: 0.5,
            bed_origin_y_mm: 1.0,
            edge_margin_mm: 5.0,
            part_spacing_mm: 3.0,
            toolhead_count: 4,
            nozzle_diameter_mm: 0.4,
            filament_density_g_cm3: 1.24,
            volumetric_speed_mm3_s: 12.0,
            tool_change_seconds: 5.0,
        }
    }

    /// Official Snapmaker U1 (0.2 mm fine nozzles, 4 SnapSwap toolheads, 270x270x270 mm).
    pub fn snapmaker_u1_02() -> Self {
        Self {
            id: "snapmaker_u1_02".to_string(),
            display_name: "Snapmaker U1 (0.2 mm Fine, 4 Toolheads)".to_string(),
            orca_printer_model: "Snapmaker U1".to_string(),
            orca_profile_name: "Snapmaker U1 (0.2 nozzle)".to_string(),
            bed_width_mm: 270.0,
            bed_depth_mm: 270.0,
            bed_height_mm: 270.0,
            bed_origin_x_mm: 0.5,
            bed_origin_y_mm: 1.0,
            edge_margin_mm: 5.0,
            part_spacing_mm: 2.5,
            toolhead_count: 4,
            nozzle_diameter_mm: 0.2,
            filament_density_g_cm3: 1.24,
            volumetric_speed_mm3_s: 4.5,
            tool_change_seconds: 5.0,
        }
    }

    pub fn builtins() -> Vec<Self> {
        vec![Self::snapmaker_u1_04(), Self::snapmaker_u1_02()]
    }

    pub fn usable_width_mm(&self) -> f32 {
        (self.bed_width_mm - 2.0 * self.edge_margin_mm).max(10.0)
    }

    pub fn usable_depth_mm(&self) -> f32 {
        (self.bed_depth_mm - 2.0 * self.edge_margin_mm).max(10.0)
    }
}
