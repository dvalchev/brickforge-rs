use serde::{Deserialize, Serialize};

/// Semantic 3D-printing fit zones tagged during LDraw primitive expansion
/// (or geometric classification during STL refit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum FitZone {
    Neutral = 0,
    Stud = 1,
    UndersideTube = 2,
    InnerWall = 3,
    OuterWall = 4,
    TechnicAxle = 5,
    TechnicAxleHole = 6,
    TechnicPin = 7,
    TechnicPinHole = 8,
    Bar = 9,
    Clip = 10,
    BallJoint = 11,
    Hinge = 12,
}

impl FitZone {
    pub const ALL: [FitZone; 13] = [
        FitZone::Neutral,
        FitZone::Stud,
        FitZone::UndersideTube,
        FitZone::InnerWall,
        FitZone::OuterWall,
        FitZone::TechnicAxle,
        FitZone::TechnicAxleHole,
        FitZone::TechnicPin,
        FitZone::TechnicPinHole,
        FitZone::Bar,
        FitZone::Clip,
        FitZone::BallJoint,
        FitZone::Hinge,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FitZone::Neutral => "Neutral surface",
            FitZone::Stud => "Studs",
            FitZone::UndersideTube => "Underside tubes",
            FitZone::InnerWall => "Inner walls",
            FitZone::OuterWall => "Outer walls",
            FitZone::TechnicAxle => "Technic axles",
            FitZone::TechnicAxleHole => "Technic axle holes",
            FitZone::TechnicPin => "Technic pins",
            FitZone::TechnicPinHole => "Technic pin holes",
            FitZone::Bar => "Bars",
            FitZone::Clip => "Clips",
            FitZone::BallJoint => "Ball joints",
            FitZone::Hinge => "Hinges",
        }
    }

    /// Distinct sRGB color for the 3D viewport "Fit Zones" overlay.
    pub fn debug_rgb(self) -> [f32; 3] {
        match self {
            FitZone::Neutral => [0.68, 0.70, 0.74],
            FitZone::Stud => [0.95, 0.28, 0.24],
            FitZone::UndersideTube => [0.18, 0.65, 0.95],
            FitZone::InnerWall => [0.22, 0.78, 0.45],
            FitZone::OuterWall => [0.96, 0.68, 0.16],
            FitZone::TechnicAxle => [0.76, 0.32, 0.92],
            FitZone::TechnicAxleHole => [0.52, 0.22, 0.78],
            FitZone::TechnicPin => [0.95, 0.42, 0.68],
            FitZone::TechnicPinHole => [0.18, 0.80, 0.80],
            FitZone::Bar => [0.88, 0.84, 0.22],
            FitZone::Clip => [0.96, 0.50, 0.22],
            FitZone::BallJoint => [0.34, 0.50, 0.96],
            FitZone::Hinge => [0.58, 0.86, 0.26],
        }
    }
}

/// 13-parameter clutch-power dimensional compensation profile (all offsets in mm).
/// Negative values shrink outward-facing geometry (or widen holes depending on normal);
/// positive values expand outward along vertex normals.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FitProfile {
    pub name: String,
    /// Uniform print scale percentage (100.0 = standard 1:1 LEGO scale, up to 1000%).
    pub print_scale_percent: f32,

    // --- Studs group ---
    /// Radial offset on top studs (mm). Slightly negative prevents over-tight clutch on FDM.
    pub stud_offset_mm: f32,
    /// Offset on underside anti-stud tubes (mm).
    pub underside_tube_offset_mm: f32,
    /// Offset on inner cavity walls (mm).
    pub inner_wall_offset_mm: f32,

    // --- Technic group ---
    pub technic_axle_offset_mm: f32,
    pub technic_axle_hole_offset_mm: f32,
    pub technic_pin_offset_mm: f32,
    pub technic_pin_hole_offset_mm: f32,

    // --- Advanced group ---
    /// Outer wall clearance (real bricks have ~0.1 mm per side nominal gap; LDraw is exact).
    pub outer_wall_offset_mm: f32,
    pub bar_offset_mm: f32,
    pub clip_offset_mm: f32,
    pub ball_joint_offset_mm: f32,
    pub hinge_offset_mm: f32,

    /// Bottom-edge inward bevel height (mm) to mitigate FDM first-layer elephant's foot.
    pub elephant_foot_chamfer_mm: f32,
}

impl Default for FitProfile {
    fn default() -> Self {
        Self::snapmaker_u1_pla_04()
    }
}

impl FitProfile {
    /// Tuned starting profile for Snapmaker U1 (0.4 mm nozzle, PLA, 0.12-0.16 mm layer height).
    pub fn snapmaker_u1_pla_04() -> Self {
        Self {
            name: "Snapmaker U1 PLA 0.4mm (Default)".to_string(),
            print_scale_percent: 100.0,
            stud_offset_mm: -0.04,
            underside_tube_offset_mm: -0.05,
            inner_wall_offset_mm: -0.04,
            technic_axle_offset_mm: -0.08,
            technic_axle_hole_offset_mm: -0.06,
            technic_pin_offset_mm: -0.06,
            technic_pin_hole_offset_mm: -0.05,
            outer_wall_offset_mm: -0.08,
            bar_offset_mm: -0.05,
            clip_offset_mm: -0.04,
            ball_joint_offset_mm: -0.05,
            hinge_offset_mm: -0.05,
            elephant_foot_chamfer_mm: 0.15,
        }
    }

    /// Fine-detail profile for Snapmaker U1 0.2 mm nozzle.
    pub fn snapmaker_u1_pla_02() -> Self {
        Self {
            name: "Snapmaker U1 PLA 0.2mm (Fine)".to_string(),
            print_scale_percent: 100.0,
            stud_offset_mm: -0.02,
            underside_tube_offset_mm: -0.03,
            inner_wall_offset_mm: -0.02,
            technic_axle_offset_mm: -0.05,
            technic_axle_hole_offset_mm: -0.04,
            technic_pin_offset_mm: -0.04,
            technic_pin_hole_offset_mm: -0.03,
            outer_wall_offset_mm: -0.06,
            bar_offset_mm: -0.03,
            clip_offset_mm: -0.02,
            ball_joint_offset_mm: -0.03,
            hinge_offset_mm: -0.03,
            elephant_foot_chamfer_mm: 0.10,
        }
    }

    /// Zero-compensation nominal LDraw dimensions (useful for comparing raw vs fitted meshes).
    pub fn nominal_zero() -> Self {
        Self {
            name: "Nominal LDraw (0.00mm)".to_string(),
            print_scale_percent: 100.0,
            stud_offset_mm: 0.0,
            underside_tube_offset_mm: 0.0,
            inner_wall_offset_mm: 0.0,
            technic_axle_offset_mm: 0.0,
            technic_axle_hole_offset_mm: 0.0,
            technic_pin_offset_mm: 0.0,
            technic_pin_hole_offset_mm: 0.0,
            outer_wall_offset_mm: 0.0,
            bar_offset_mm: 0.0,
            clip_offset_mm: 0.0,
            ball_joint_offset_mm: 0.0,
            hinge_offset_mm: 0.0,
            elephant_foot_chamfer_mm: 0.0,
        }
    }

    pub fn offset_for(&self, zone: FitZone) -> f32 {
        match zone {
            FitZone::Neutral => 0.0,
            FitZone::Stud => self.stud_offset_mm,
            FitZone::UndersideTube => self.underside_tube_offset_mm,
            FitZone::InnerWall => self.inner_wall_offset_mm,
            FitZone::OuterWall => self.outer_wall_offset_mm,
            FitZone::TechnicAxle => self.technic_axle_offset_mm,
            FitZone::TechnicAxleHole => self.technic_axle_hole_offset_mm,
            FitZone::TechnicPin => self.technic_pin_offset_mm,
            FitZone::TechnicPinHole => self.technic_pin_hole_offset_mm,
            FitZone::Bar => self.bar_offset_mm,
            FitZone::Clip => self.clip_offset_mm,
            FitZone::BallJoint => self.ball_joint_offset_mm,
            FitZone::Hinge => self.hinge_offset_mm,
        }
    }

    /// Encodes a compact human-shareable fit code for classrooms (e.g. `BF1:S-40:T-50:...`).
    pub fn to_fit_code(&self) -> String {
        let um = |v: f32| (v * 1000.0).round() as i32;
        format!(
            "BF1:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}:{}",
            (self.print_scale_percent * 10.0).round() as i32,
            um(self.stud_offset_mm),
            um(self.underside_tube_offset_mm),
            um(self.inner_wall_offset_mm),
            um(self.outer_wall_offset_mm),
            um(self.technic_axle_offset_mm),
            um(self.technic_axle_hole_offset_mm),
            um(self.technic_pin_offset_mm),
            um(self.technic_pin_hole_offset_mm),
            um(self.bar_offset_mm),
            um(self.clip_offset_mm),
            um(self.ball_joint_offset_mm),
            um(self.hinge_offset_mm),
            um(self.elephant_foot_chamfer_mm),
        )
    }

    pub fn from_fit_code(code: &str) -> Option<Self> {
        let parts: Vec<&str> = code.trim().split(':').collect();
        if parts.len() != 15 || parts[0] != "BF1" {
            return None;
        }
        let p = |i: usize| parts[i].parse::<i32>().ok();
        let mm = |i: usize| p(i).map(|v| v as f32 / 1000.0);
        Some(Self {
            name: "Imported Fit Code".to_string(),
            print_scale_percent: p(1)? as f32 / 10.0,
            stud_offset_mm: mm(2)?,
            underside_tube_offset_mm: mm(3)?,
            inner_wall_offset_mm: mm(4)?,
            outer_wall_offset_mm: mm(5)?,
            technic_axle_offset_mm: mm(6)?,
            technic_axle_hole_offset_mm: mm(7)?,
            technic_pin_offset_mm: mm(8)?,
            technic_pin_hole_offset_mm: mm(9)?,
            bar_offset_mm: mm(10)?,
            clip_offset_mm: mm(11)?,
            ball_joint_offset_mm: mm(12)?,
            hinge_offset_mm: mm(13)?,
            elephant_foot_chamfer_mm: mm(14)?,
        })
    }

    /// Saves this fit profile as JSON inside `profiles_dir/<sanitized_name>.json`.
    pub fn save_to_dir(&self, profiles_dir: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
        std::fs::create_dir_all(profiles_dir)?;
        let slug: String = self
            .name
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let filename = if slug.is_empty() {
            "custom_profile.json".to_string()
        } else {
            format!("{}.json", slug)
        };
        let path = profiles_dir.join(filename);
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(&path, json)?;
        Ok(path)
    }

    /// Loads all saved user profiles from `profiles_dir/*.json`, preceded by built-in defaults.
    pub fn load_all_profiles(profiles_dir: &std::path::Path) -> Vec<Self> {
        let mut list = vec![
            Self::snapmaker_u1_pla_04(),
            Self::snapmaker_u1_pla_02(),
            Self::nominal_zero(),
        ];
        if let Ok(entries) = std::fs::read_dir(profiles_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Ok(text) = std::fs::read_to_string(&p) {
                        if let Ok(prof) = serde_json::from_str::<FitProfile>(&text) {
                            list.push(prof);
                        }
                    }
                }
            }
        }
        list
    }
}
