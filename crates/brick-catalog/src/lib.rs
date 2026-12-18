//! Online & offline parts/sets catalog powered by Rebrickable bulk CSV dumps,
//! SQLite FTS5 full-text search, and optional live Rebrickable REST API v3 queries.

pub mod api;
pub mod db;
pub mod import;
pub mod instructions;
pub mod sync;

pub use api::RebrickableApiClient;
pub use db::{CatalogDb, CatalogStats, SetSizeFilter, SetSortOrder};
pub use import::import_parts_list;
pub use instructions::{
    base_set_number, download_instruction_pdf, fetch_lego_instruction_pdfs, lego_instructions_url,
    rebrickable_set_url, InstructionBooklet,
};
pub use sync::{sync_rebrickable_csvs, SyncProgress};
