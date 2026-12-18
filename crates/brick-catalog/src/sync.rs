use std::io::BufReader;

use anyhow::{Context, Result};
use flate2::read::GzDecoder;
use rusqlite::params;
use serde::Deserialize;

use crate::db::{normalize_ldraw_id, CatalogDb, CatalogStats};

const BASE_URL: &str = "https://cdn.rebrickable.com/media/downloads";

#[derive(Debug, Clone)]
pub struct SyncProgress {
    pub stage: String,
    pub fraction: f32,
}

#[derive(Deserialize)]
struct CsvColor {
    id: i32,
    name: String,
    rgb: String,
    is_trans: String,
}

#[derive(Deserialize)]
struct CsvSet {
    set_num: String,
    name: String,
    year: i32,
    theme_id: i32,
    num_parts: i32,
    #[serde(default)]
    img_url: Option<String>,
}

#[derive(Deserialize)]
struct CsvPart {
    part_num: String,
    name: String,
    part_cat_id: i32,
    #[serde(default)]
    part_material: String,
}

#[derive(Deserialize)]
struct CsvInventory {
    id: i64,
    version: i32,
    set_num: String,
}

#[derive(Deserialize)]
struct CsvInventoryPart {
    inventory_id: i64,
    part_num: String,
    color_id: i32,
    quantity: i32,
    is_spare: String,
}

/// Downloads Rebrickable's public bulk CSV dumps (no API key required) and populates
/// the local SQLite + FTS5 catalog inside atomic transactions.
pub fn sync_rebrickable_csvs<F>(db: &mut CatalogDb, mut on_progress: F) -> Result<CatalogStats>
where
    F: FnMut(SyncProgress),
{
    let client = reqwest::blocking::Client::builder()
        .user_agent("BrickForge-RS/0.1 (Educational)")
        .build()?;

    let fetch_gz = |filename: &str| -> Result<Vec<u8>> {
        let url = format!("{}/{}", BASE_URL, filename);
        let resp = client
            .get(&url)
            .send()
            .with_context(|| format!("Failed to GET {}", url))?
            .error_for_status()
            .with_context(|| format!("HTTP error downloading {}", url))?;
        Ok(resp.bytes()?.to_vec())
    };

    // 1. Colors
    on_progress(SyncProgress {
        stage: "Downloading colors.csv.gz...".into(),
        fraction: 0.05,
    });
    let bytes = fetch_gz("colors.csv.gz")?;
    {
        let tx = db.conn.transaction()?;
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO colors(id, name, rgb, is_trans) VALUES(?1, ?2, ?3, ?4)",
        )?;
        let mut rdr = csv::Reader::from_reader(BufReader::new(GzDecoder::new(&bytes[..])));
        for row in rdr.deserialize::<CsvColor>() {
            if let Ok(c) = row {
                let trans = if c.is_trans.eq_ignore_ascii_case("t") || c.is_trans == "1" {
                    1
                } else {
                    0
                };
                stmt.execute(params![c.id, c.name, c.rgb, trans])?;
            }
        }
        drop(stmt);
        tx.commit()?;
    }

    // 2. Sets
    on_progress(SyncProgress {
        stage: "Downloading sets.csv.gz...".into(),
        fraction: 0.20,
    });
    let bytes = fetch_gz("sets.csv.gz")?;
    {
        let tx = db.conn.transaction()?;
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO sets(set_num, name, year, theme_id, num_parts, img_url) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        let mut rdr = csv::Reader::from_reader(BufReader::new(GzDecoder::new(&bytes[..])));
        for row in rdr.deserialize::<CsvSet>() {
            if let Ok(s) = row {
                stmt.execute(params![
                    s.set_num, s.name, s.year, s.theme_id, s.num_parts, s.img_url
                ])?;
            }
        }
        drop(stmt);
        tx.commit()?;
    }

    // 3. Parts
    on_progress(SyncProgress {
        stage: "Downloading parts.csv.gz...".into(),
        fraction: 0.40,
    });
    let bytes = fetch_gz("parts.csv.gz")?;
    {
        let tx = db.conn.transaction()?;
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO parts(part_num, name, part_cat_id, part_material, ldraw_id) VALUES(?1, ?2, ?3, ?4, ?5)",
        )?;
        let mut rdr = csv::Reader::from_reader(BufReader::new(GzDecoder::new(&bytes[..])));
        for row in rdr.deserialize::<CsvPart>() {
            if let Ok(p) = row {
                let ldraw = normalize_ldraw_id(&p.part_num);
                let mat = if p.part_material.is_empty() {
                    "Plastic".to_string()
                } else {
                    p.part_material
                };
                stmt.execute(params![p.part_num, p.name, p.part_cat_id, mat, ldraw])?;
            }
        }
        drop(stmt);
        tx.commit()?;
    }

    // 4. Inventories
    on_progress(SyncProgress {
        stage: "Downloading inventories.csv.gz...".into(),
        fraction: 0.60,
    });
    let bytes = fetch_gz("inventories.csv.gz")?;
    {
        let tx = db.conn.transaction()?;
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO inventories(id, version, set_num) VALUES(?1, ?2, ?3)",
        )?;
        let mut rdr = csv::Reader::from_reader(BufReader::new(GzDecoder::new(&bytes[..])));
        for row in rdr.deserialize::<CsvInventory>() {
            if let Ok(inv) = row {
                stmt.execute(params![inv.id, inv.version, inv.set_num])?;
            }
        }
        drop(stmt);
        tx.commit()?;
    }

    // 5. Inventory Parts
    on_progress(SyncProgress {
        stage: "Downloading & indexing inventory_parts.csv.gz...".into(),
        fraction: 0.75,
    });
    let bytes = fetch_gz("inventory_parts.csv.gz")?;
    {
        let tx = db.conn.transaction()?;
        tx.execute("DELETE FROM inventory_parts WHERE inventory_id != 999999", [])?;
        let mut stmt = tx.prepare(
            "INSERT INTO inventory_parts(inventory_id, part_num, color_id, quantity, is_spare) VALUES(?1, ?2, ?3, ?4, ?5)",
        )?;
        let mut rdr = csv::Reader::from_reader(BufReader::new(GzDecoder::new(&bytes[..])));
        for row in rdr.deserialize::<CsvInventoryPart>() {
            if let Ok(ip) = row {
                let spare = if ip.is_spare.eq_ignore_ascii_case("t") || ip.is_spare == "1" {
                    1
                } else {
                    0
                };
                stmt.execute(params![
                    ip.inventory_id,
                    ip.part_num,
                    ip.color_id,
                    ip.quantity,
                    spare
                ])?;
            }
        }
        drop(stmt);
        tx.commit()?;
    }

    on_progress(SyncProgress {
        stage: "Backfilling part counts & rebuilding FTS5 index...".into(),
        fraction: 0.90,
    });
    db.conn.execute_batch(
        "
        UPDATE sets
        SET num_parts = COALESCE((
            SELECT SUM(ip.quantity)
            FROM inventories i
            JOIN inventory_parts ip ON ip.inventory_id = i.id
            WHERE i.set_num = sets.set_num AND ip.is_spare = 0
        ), 0)
        WHERE num_parts = 0;
        ",
    )?;
    db.rebuild_fts()?;

    on_progress(SyncProgress {
        stage: "Catalog sync complete!".into(),
        fraction: 1.0,
    });
    db.stats()
}
