use std::path::Path;

use anyhow::{Context, Result};
use brick_core::{BrickColor, InventoryItem, PartSummary, SetSummary};
use rusqlite::{params, Connection};

#[derive(Debug, Clone, Default)]
pub struct CatalogStats {
    pub sets_count: usize,
    pub parts_count: usize,
    pub colors_count: usize,
    pub inventory_rows: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetSortOrder {
    NewestFirst,
    MostPieces,
    FewestPieces,
    NameAsc,
    SetNumAsc,
}

impl SetSortOrder {
    pub fn label(self) -> &'static str {
        match self {
            Self::NewestFirst => "Newest first",
            Self::MostPieces => "Most pieces",
            Self::FewestPieces => "Fewest pieces",
            Self::NameAsc => "Name (A–Z)",
            Self::SetNumAsc => "Set #",
        }
    }

    pub const ALL: [Self; 5] = [
        Self::NewestFirst,
        Self::MostPieces,
        Self::FewestPieces,
        Self::NameAsc,
        Self::SetNumAsc,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetSizeFilter {
    All,
    Small,
    Medium,
    Large,
    Giant,
}

impl SetSizeFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All sizes",
            Self::Small => "Small (<250 pcs)",
            Self::Medium => "Medium (250–999)",
            Self::Large => "Large (1000–2999)",
            Self::Giant => "Giant (3000+ pcs)",
        }
    }

    pub fn bounds(self) -> (Option<i32>, Option<i32>) {
        match self {
            Self::All => (None, None),
            Self::Small => (Some(1), Some(249)),
            Self::Medium => (Some(250), Some(999)),
            Self::Large => (Some(1000), Some(2999)),
            Self::Giant => (Some(3000), None),
        }
    }

    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Small,
        Self::Medium,
        Self::Large,
        Self::Giant,
    ];
}

pub struct CatalogDb {
    pub(crate) conn: Connection,
}

impl CatalogDb {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("Failed to open catalog SQLite DB at {}", path.display()))?;
        let db = Self { conn };
        db.init_schema()?;
        db.seed_starter_if_empty()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.init_schema()?;
        db.seed_starter_if_empty()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS colors (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                rgb TEXT NOT NULL,
                is_trans INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS sets (
                set_num TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                year INTEGER NOT NULL DEFAULT 0,
                theme_id INTEGER NOT NULL DEFAULT 0,
                num_parts INTEGER NOT NULL DEFAULT 0,
                img_url TEXT
            );

            CREATE TABLE IF NOT EXISTS parts (
                part_num TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                part_cat_id INTEGER NOT NULL DEFAULT 0,
                part_material TEXT NOT NULL DEFAULT 'Plastic',
                ldraw_id TEXT
            );

            CREATE TABLE IF NOT EXISTS inventories (
                id INTEGER PRIMARY KEY,
                version INTEGER NOT NULL DEFAULT 1,
                set_num TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_inventories_set_num ON inventories(set_num);

            CREATE TABLE IF NOT EXISTS inventory_parts (
                inventory_id INTEGER NOT NULL,
                part_num TEXT NOT NULL,
                color_id INTEGER NOT NULL,
                quantity INTEGER NOT NULL,
                is_spare INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_inv_parts_inv_id ON inventory_parts(inventory_id);

            CREATE VIRTUAL TABLE IF NOT EXISTS sets_fts USING fts5(
                set_num,
                name,
                content='sets',
                content_rowid='rowid'
            );

            CREATE VIRTUAL TABLE IF NOT EXISTS parts_fts USING fts5(
                part_num,
                name,
                ldraw_id,
                content='parts',
                content_rowid='rowid'
            );
            ",
        )?;
        Ok(())
    }

    pub fn rebuild_fts(&self) -> Result<()> {
        self.conn.execute_batch(
            "
            INSERT INTO sets_fts(sets_fts) VALUES('rebuild');
            INSERT INTO parts_fts(parts_fts) VALUES('rebuild');
            ",
        )?;
        Ok(())
    }

    /// Seeds a minimal built-in educational starter catalog when the DB is brand new,
    /// so the user can test parts, fit zones, and Snapmaker U1 export before syncing online.
    fn seed_starter_if_empty(&self) -> Result<()> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM parts", [], |r| r.get(0))?;
        if count > 0 {
            return Ok(());
        }

        let tx = self.conn.unchecked_transaction()?;
        let colors = [
            (4, "Red", "C91A09", 0),
            (1, "Blue", "0055BF", 0),
            (14, "Yellow", "F2CD37", 0),
            (2, "Green", "237841", 0),
            (15, "White", "FFFFFF", 0),
            (0, "Black", "05131D", 0),
            (71, "Light Bluish Gray", "A0A5A9", 0),
            (72, "Dark Bluish Gray", "6C6E68", 0),
        ];
        for (id, name, rgb, trans) in colors {
            tx.execute(
                "INSERT OR IGNORE INTO colors(id, name, rgb, is_trans) VALUES(?1, ?2, ?3, ?4)",
                params![id, name, rgb, trans],
            )?;
        }

        let parts = [
            ("3001", "Brick 2 x 4", 11, "Plastic", "3001"),
            ("3003", "Brick 2 x 2", 11, "Plastic", "3003"),
            ("3004", "Brick 1 x 2", 11, "Plastic", "3004"),
            ("3005", "Brick 1 x 1", 11, "Plastic", "3005"),
            ("3020", "Plate 2 x 4", 14, "Plastic", "3020"),
            ("3022", "Plate 2 x 2", 14, "Plastic", "3022"),
            ("3024", "Plate 1 x 1", 14, "Plastic", "3024"),
            ("3068b", "Tile 2 x 2 with Groove", 19, "Plastic", "3068b"),
            ("3039", "Slope 45° 2 x 2", 3, "Plastic", "3039"),
            ("32524", "Technic Beam 1 x 7 Thick", 51, "Plastic", "32524"),
            ("3705", "Technic Axle 4L", 46, "Plastic", "3705"),
            ("2780", "Technic Pin with Friction Ridges", 53, "Plastic", "2780"),
        ];
        for (num, name, cat, mat, ldraw) in parts {
            tx.execute(
                "INSERT OR IGNORE INTO parts(part_num, name, part_cat_id, part_material, ldraw_id) VALUES(?1, ?2, ?3, ?4, ?5)",
                params![num, name, cat, mat, ldraw],
            )?;
        }

        tx.execute(
            "INSERT OR IGNORE INTO sets(set_num, name, year, theme_id, num_parts, img_url) VALUES('EDU-001', 'Snapmaker U1 4-Color Starter Kit', 2026, 1, 14, NULL)",
            [],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO inventories(id, version, set_num) VALUES(999999, 1, 'EDU-001')",
            [],
        )?;
        let demo_items = [
            ("3001", 4, 4),  // 4 Red 2x4 bricks
            ("3001", 1, 4),  // 4 Blue 2x4 bricks
            ("3003", 14, 2), // 2 Yellow 2x2 bricks
            ("3020", 2, 2),  // 2 Green 2x4 plates
            ("32524", 71, 1),
            ("2780", 0, 1),
        ];
        for (p, c, q) in demo_items {
            tx.execute(
                "INSERT INTO inventory_parts(inventory_id, part_num, color_id, quantity, is_spare) VALUES(999999, ?1, ?2, ?3, 0)",
                params![p, c, q],
            )?;
        }
        tx.commit()?;
        self.rebuild_fts()?;
        Ok(())
    }

    pub fn stats(&self) -> Result<CatalogStats> {
        let sets_count: i64 = self.conn.query_row("SELECT COUNT(*) FROM sets", [], |r| r.get(0))?;
        let parts_count: i64 = self.conn.query_row("SELECT COUNT(*) FROM parts", [], |r| r.get(0))?;
        let colors_count: i64 = self.conn.query_row("SELECT COUNT(*) FROM colors", [], |r| r.get(0))?;
        let inventory_rows: i64 =
            self.conn.query_row("SELECT COUNT(*) FROM inventory_parts", [], |r| r.get(0))?;
        Ok(CatalogStats {
            sets_count: sets_count as usize,
            parts_count: parts_count as usize,
            colors_count: colors_count as usize,
            inventory_rows: inventory_rows as usize,
        })
    }

    /// Searches sets by set number or name using FTS5 + prefix matching.
    /// Computes effective part count from `inventory_parts` when `sets.num_parts = 0`
    /// and prioritizes sets that actually contain bricks over 0-piece books/gear.
    pub fn search_sets(&self, query: &str, limit: usize) -> Result<Vec<SetSummary>> {
        let q = query.trim();
        if q.is_empty() {
            let mut stmt = self.conn.prepare(
                "
                SELECT s.set_num, s.name, s.year, s.theme_id,
                       CASE WHEN s.num_parts > 0 THEN s.num_parts
                            ELSE COALESCE((
                                SELECT SUM(ip.quantity)
                                FROM inventories i
                                JOIN inventory_parts ip ON ip.inventory_id = i.id
                                WHERE i.set_num = s.set_num AND ip.is_spare = 0
                            ), 0)
                       END AS eff_parts,
                       s.img_url
                FROM sets s
                WHERE s.num_parts > 0
                ORDER BY s.year DESC, eff_parts DESC
                LIMIT ?1
                ",
            )?;
            let rows = stmt.query_map(params![limit as i64], map_set_row)?;
            return rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into);
        }

        let like = format!("%{}%", q);
        let fts_query = build_fts_query(q);

        let mut stmt = self.conn.prepare(
            "
            SELECT s.set_num, s.name, s.year, s.theme_id,
                   CASE WHEN s.num_parts > 0 THEN s.num_parts
                        ELSE COALESCE((
                            SELECT SUM(ip.quantity)
                            FROM inventories i
                            JOIN inventory_parts ip ON ip.inventory_id = i.id
                            WHERE i.set_num = s.set_num AND ip.is_spare = 0
                        ), 0)
                   END AS eff_parts,
                   s.img_url
            FROM sets s
            WHERE s.set_num LIKE ?1
               OR s.rowid IN (SELECT rowid FROM sets_fts WHERE sets_fts MATCH ?2)
            ORDER BY
                CASE WHEN LOWER(s.set_num) = LOWER(?3) THEN 0
                     WHEN LOWER(s.set_num) LIKE LOWER(?4) THEN 1
                     ELSE 2 END,
                CASE WHEN eff_parts > 0 THEN 0 ELSE 1 END,
                eff_parts DESC
            LIMIT ?5
            ",
        )?;
        let prefix = format!("{}%", q);
        let rows = stmt.query_map(
            params![like, fts_query, q, prefix, limit as i64],
            map_set_row,
        )?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Returns all distinct release years present in the local sets database (newest first).
    pub fn list_set_years(&self) -> Result<Vec<i32>> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT year FROM sets WHERE num_parts > 0 AND year > 0 ORDER BY year DESC",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, i32>(0))?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Paginated, filterable, sortable browse across all sets in the local SQLite database.
    /// Returns `(page_sets, total_matching_count)` so the UI can page through the full catalog.
    pub fn browse_sets(
        &self,
        query: &str,
        year: Option<i32>,
        size_filter: SetSizeFilter,
        sort: SetSortOrder,
        limit: usize,
        offset: usize,
    ) -> Result<(Vec<SetSummary>, usize)> {
        let q = query.trim();
        let (min_parts, max_parts) = size_filter.bounds();
        let min_p = min_parts.unwrap_or(1);
        let max_p = max_parts.unwrap_or(i32::MAX);
        let year_val = year.unwrap_or(-1);

        let order_clause = match sort {
            SetSortOrder::NewestFirst => "s.year DESC, s.num_parts DESC, s.set_num ASC",
            SetSortOrder::MostPieces => "s.num_parts DESC, s.year DESC, s.set_num ASC",
            SetSortOrder::FewestPieces => "s.num_parts ASC, s.year DESC, s.set_num ASC",
            SetSortOrder::NameAsc => "LOWER(s.name) ASC, s.year DESC",
            SetSortOrder::SetNumAsc => "s.set_num ASC",
        };

        if q.is_empty() {
            let total: i64 = self.conn.query_row(
                "
                SELECT COUNT(*)
                FROM sets s
                WHERE s.num_parts >= ?1 AND s.num_parts <= ?2
                  AND (?3 < 0 OR s.year = ?3)
                ",
                params![min_p, max_p, year_val],
                |r| r.get(0),
            )?;

            let sql = format!(
                "
                SELECT s.set_num, s.name, s.year, s.theme_id, s.num_parts, s.img_url
                FROM sets s
                WHERE s.num_parts >= ?1 AND s.num_parts <= ?2
                  AND (?3 < 0 OR s.year = ?3)
                ORDER BY {order_clause}
                LIMIT ?4 OFFSET ?5
                "
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let rows = stmt.query_map(
                params![min_p, max_p, year_val, limit as i64, offset as i64],
                map_set_row,
            )?;
            let items = rows.collect::<std::result::Result<Vec<_>, _>>()?;
            return Ok((items, total as usize));
        }

        let like = format!("%{}%", q);
        let fts_query = build_fts_query(q);
        let prefix = format!("{}%", q);

        let total: i64 = self.conn.query_row(
            "
            SELECT COUNT(*)
            FROM sets s
            WHERE (s.set_num LIKE ?1 OR s.rowid IN (SELECT rowid FROM sets_fts WHERE sets_fts MATCH ?2))
              AND s.num_parts >= ?3 AND s.num_parts <= ?4
              AND (?5 < 0 OR s.year = ?5)
            ",
            params![like, fts_query, min_p, max_p, year_val],
            |r| r.get(0),
        )?;

        let sql = format!(
            "
            SELECT s.set_num, s.name, s.year, s.theme_id, s.num_parts, s.img_url
            FROM sets s
            WHERE (s.set_num LIKE ?1 OR s.rowid IN (SELECT rowid FROM sets_fts WHERE sets_fts MATCH ?2))
              AND s.num_parts >= ?3 AND s.num_parts <= ?4
              AND (?5 < 0 OR s.year = ?5)
            ORDER BY
                CASE WHEN LOWER(s.set_num) = LOWER(?6) THEN 0
                     WHEN LOWER(s.set_num) LIKE LOWER(?7) THEN 1
                     ELSE 2 END,
                {order_clause}
            LIMIT ?8 OFFSET ?9
            "
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(
            params![
                like,
                fts_query,
                min_p,
                max_p,
                year_val,
                q,
                prefix,
                limit as i64,
                offset as i64
            ],
            map_set_row,
        )?;
        let items = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok((items, total as usize))
    }

    /// Searches parts by part number, LDraw ID, or name using FTS5 + prefix matching.
    pub fn search_parts(&self, query: &str, limit: usize) -> Result<Vec<PartSummary>> {
        let q = query.trim();
        if q.is_empty() {
            let mut stmt = self.conn.prepare(
                "SELECT part_num, name, part_cat_id, part_material, ldraw_id FROM parts LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit as i64], map_part_row)?;
            return rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into);
        }

        let like = format!("%{}%", q);
        let fts_query = build_fts_query(q);
        let prefix = format!("{}%", q);

        let mut stmt = self.conn.prepare(
            "
            SELECT p.part_num, p.name, p.part_cat_id, p.part_material, p.ldraw_id
            FROM parts p
            WHERE p.part_num LIKE ?1
               OR p.rowid IN (SELECT rowid FROM parts_fts WHERE parts_fts MATCH ?2)
            ORDER BY
                CASE WHEN LOWER(p.part_num) = LOWER(?3) THEN 0
                     WHEN LOWER(p.part_num) LIKE LOWER(?4) THEN 1
                     ELSE 2 END,
                LENGTH(p.part_num) ASC
            LIMIT ?5
            ",
        )?;
        let rows = stmt.query_map(
            params![like, fts_query, q, prefix, limit as i64],
            map_part_row,
        )?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Loads the complete unlimited inventory for a given set number (accepts `"10305"` or `"10305-1"`).
    pub fn get_set_inventory(&self, set_num: &str) -> Result<(Option<SetSummary>, Vec<InventoryItem>)> {
        let normalized = normalize_set_num(set_num);
        let set_info = self
            .conn
            .query_row(
                "SELECT set_num, name, year, theme_id, num_parts, img_url FROM sets WHERE LOWER(set_num) = LOWER(?1) OR LOWER(set_num) = LOWER(?2) LIMIT 1",
                params![set_num.trim(), normalized],
                map_set_row,
            )
            .ok();

        let target_set_num = set_info
            .as_ref()
            .map(|s| s.set_num.clone())
            .unwrap_or(normalized);

        let inv_id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM inventories WHERE LOWER(set_num) = LOWER(?1) ORDER BY version DESC LIMIT 1",
                params![target_set_num],
                |r| r.get(0),
            )
            .ok();

        let Some(inv_id) = inv_id else {
            return Ok((set_info, Vec::new()));
        };

        let mut stmt = self.conn.prepare(
            "
            SELECT
                ip.part_num,
                COALESCE(p.name, ip.part_num) AS part_name,
                COALESCE(p.ldraw_id, ip.part_num) AS ldraw_id,
                ip.color_id,
                COALESCE(c.name, 'Unknown') AS color_name,
                COALESCE(c.rgb, 'CCCCCC') AS color_rgb,
                COALESCE(c.is_trans, 0) AS is_trans,
                SUM(ip.quantity) AS total_qty,
                ip.is_spare
            FROM inventory_parts ip
            LEFT JOIN parts p ON p.part_num = ip.part_num
            LEFT JOIN colors c ON c.id = ip.color_id
            WHERE ip.inventory_id = ?1
            GROUP BY ip.part_num, ip.color_id, ip.is_spare
            ORDER BY total_qty DESC, ip.part_num ASC
            ",
        )?;

        let rows = stmt.query_map(params![inv_id], |r| {
            let part_num: String = r.get(0)?;
            let raw_ldraw: String = r.get(2)?;
            Ok(InventoryItem {
                part_num: part_num.clone(),
                part_name: r.get(1)?,
                ldraw_id: normalize_ldraw_id(&raw_ldraw),
                color: BrickColor {
                    id: r.get(3)?,
                    name: r.get(4)?,
                    rgb: r.get(5)?,
                    is_trans: r.get::<_, i32>(6)? != 0,
                },
                quantity: r.get::<_, i64>(7)? as u32,
                is_spare: r.get::<_, i32>(8)? != 0,
            })
        })?;

        let items = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok((set_info, items))
    }

    pub fn list_colors(&self) -> Result<Vec<BrickColor>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, rgb, is_trans FROM colors ORDER BY name ASC")?;
        let rows = stmt.query_map([], |r| {
            Ok(BrickColor {
                id: r.get(0)?,
                name: r.get(1)?,
                rgb: r.get(2)?,
                is_trans: r.get::<_, i32>(3)? != 0,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_color(&self, color_id: i32) -> BrickColor {
        self.conn
            .query_row(
                "SELECT id, name, rgb, is_trans FROM colors WHERE id = ?1",
                params![color_id],
                |r| {
                    Ok(BrickColor {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        rgb: r.get(2)?,
                        is_trans: r.get::<_, i32>(3)? != 0,
                    })
                },
            )
            .unwrap_or(BrickColor {
                id: color_id,
                name: "Red".to_string(),
                rgb: "C91A09".to_string(),
                is_trans: false,
            })
    }
}

fn map_set_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SetSummary> {
    Ok(SetSummary {
        set_num: r.get(0)?,
        name: r.get(1)?,
        year: r.get(2)?,
        theme_id: r.get(3)?,
        num_parts: r.get(4)?,
        img_url: r.get(5)?,
    })
}

fn map_part_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PartSummary> {
    Ok(PartSummary {
        part_num: r.get(0)?,
        name: r.get(1)?,
        part_cat_id: r.get(2)?,
        part_material: r.get(3)?,
        ldraw_id: r.get(4)?,
    })
}

fn build_fts_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split_whitespace()
        .filter_map(|t| {
            let clean: String = t
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if clean.is_empty() {
                None
            } else {
                Some(format!("\"{}\"*", clean))
            }
        })
        .collect();
    if tokens.is_empty() {
        "\"\"".to_string()
    } else {
        tokens.join(" AND ")
    }
}

pub fn normalize_set_num(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains('-') || trimmed.eq_ignore_ascii_case("EDU-001") {
        trimmed.to_string()
    } else if trimmed.chars().all(|c| c.is_ascii_digit()) && !trimmed.is_empty() {
        format!("{}-1", trimmed)
    } else {
        trimmed.to_string()
    }
}

pub fn normalize_ldraw_id(raw: &str) -> String {
    let base = raw.trim().trim_end_matches(".dat").to_lowercase();
    // Common Rebrickable printed-part suffixes like `3001pr0001` fall back to base mold `3001`
    if let Some(idx) = base.find("pr") {
        if idx >= 3 && base[..idx].chars().all(|c| c.is_ascii_digit()) {
            return base[..idx].to_string();
        }
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_catalog_search_and_inventory() {
        let db = CatalogDb::open_in_memory().unwrap();
        let sets = db.search_sets("Starter", 10).unwrap();
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].set_num, "EDU-001");

        let parts = db.search_parts("Brick 2 x 4", 10).unwrap();
        assert!(parts.iter().any(|p| p.part_num == "3001"));

        let (set, inv) = db.get_set_inventory("EDU-001").unwrap();
        assert!(set.is_some());
        assert_eq!(inv.len(), 6);
        assert_eq!(normalize_set_num("10305"), "10305-1");
        assert_eq!(normalize_ldraw_id("3001pr0042"), "3001");
    }
}
