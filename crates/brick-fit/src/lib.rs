//! 13-zone dimensional clutch-power compensation engine, watertight mesh repair,
//! Snapmaker U1 calibration test bar generator, and custom STL refit tool.

pub mod calibration;
pub mod offset;
pub mod repair;
pub mod stl_refit;

pub use calibration::{
    generate_calibration_plate, CalibrationCoupon, CalibrationSelections,
    CALIBRATION_STEP_DELTAS_MM,
};
pub use offset::apply_fit_profile;
pub use repair::{repair_mesh, MeshHealth};
pub use stl_refit::import_and_classify_stl;
