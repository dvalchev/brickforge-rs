//! LDraw `.dat` / `.ldr` recursive parser, official library downloader,
//! semantic Fit-Zone primitive tagger, and procedural educational starter bricks.

pub mod library;
pub mod parser;
pub mod procedural;

pub use library::{download_ldraw_library, LDrawLibrary};
pub use parser::parse_ldraw_part;
pub use procedural::generate_procedural_brick;
