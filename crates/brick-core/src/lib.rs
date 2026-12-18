//! Shared domain types for BrickForge-RS:
//! - Catalog entities (Set, Part, Color, InventoryItem)
//! - Semantic 13-zone FitZone enum & FitProfile settings
//! - Tagged 3D triangle mesh (with per-triangle FitZone metadata)
//! - Printer profiles (Snapmaker U1 first-class defaults)

pub mod color_reduce;
pub mod fit;
pub mod mesh;
pub mod model;
pub mod paths;
pub mod printer;

pub use color_reduce::{
    color_delta_e, reduce_colors_by_similarity, ColorRemapResult, MergedColorGroup,
};
pub use fit::{FitProfile, FitZone};
pub use mesh::{TaggedMesh, Triangle, Vec3Ext};
pub use model::{BrickColor, InventoryItem, PartSummary, ProjectItem, SetSummary};
pub use paths::AppPaths;
pub use printer::{ColorPackingMode, PrinterProfile};
