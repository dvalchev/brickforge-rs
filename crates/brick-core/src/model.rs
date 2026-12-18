use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrickColor {
    pub id: i32,
    pub name: String,
    /// 6-character hex RGB without leading `#` (e.g. `"C91A09"`).
    pub rgb: String,
    pub is_trans: bool,
}

impl BrickColor {
    pub fn rgb_f32(&self) -> [f32; 3] {
        let hex = self.rgb.trim_start_matches('#');
        if hex.len() != 6 {
            return [0.75, 0.75, 0.75];
        }
        let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(180) as f32 / 255.0;
        let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(180) as f32 / 255.0;
        let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(180) as f32 / 255.0;
        [r, g, b]
    }

    pub fn hex_with_hash(&self) -> String {
        let clean = self.rgb.trim_start_matches('#');
        if clean.len() == 6 {
            format!("#{}", clean.to_uppercase())
        } else {
            "#CCCCCC".to_string()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetSummary {
    pub set_num: String,
    pub name: String,
    pub year: i32,
    pub theme_id: i32,
    pub num_parts: i32,
    pub img_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartSummary {
    pub part_num: String,
    pub name: String,
    pub part_cat_id: i32,
    pub part_material: String,
    pub ldraw_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryItem {
    pub part_num: String,
    pub part_name: String,
    pub ldraw_id: String,
    pub color: BrickColor,
    pub quantity: u32,
    pub is_spare: bool,
}

/// An item in the user's active print queue (from a loaded Set, Part Picker, or custom STL).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectItem {
    pub part_num: String,
    pub part_name: String,
    pub ldraw_id: String,
    pub color: BrickColor,
    pub quantity: u32,
    pub enabled: bool,
    pub has_geometry: bool,
}

impl From<InventoryItem> for ProjectItem {
    fn from(item: InventoryItem) -> Self {
        Self {
            part_num: item.part_num,
            part_name: item.part_name,
            ldraw_id: item.ldraw_id,
            color: item.color,
            quantity: item.quantity,
            enabled: !item.is_spare,
            has_geometry: true,
        }
    }
}
