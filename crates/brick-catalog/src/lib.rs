//! Online & offline parts/sets catalog powered by Rebrickable bulk CSV dumps,
//! SQLite FTS5 full-text search, and optional live Rebrickable REST API v3 queries.

pub mod api;
pub mod db;
pub mod import;
pub mod sync;

pub use api::RebrickableApiClient;
pub use db::{CatalogDb, CatalogStats};
pub use import::import_parts_list;
pub use sync::{sync_rebrickable_csvs, SyncProgress};
