use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};
use brick_core::{InventoryItem, ProjectItem};

use crate::db::{normalize_ldraw_id, CatalogDb};

/// Imports a parts list from BrickLink XML (`.xml`), Rebrickable CSV (`.csv`),
/// or an LDraw model (`.ldr` / `.mpd`) into unlimited `ProjectItem`s.
pub fn import_parts_list(path: &Path, db: &CatalogDb) -> Result<(String, Vec<ProjectItem>)> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported List")
        .to_string();

    let items = match ext.as_str() {
        "xml" => parse_bricklink_xml(&content, db)?,
        "csv" => parse_rebrickable_csv(&content, db)?,
        "ldr" | "mpd" => parse_ldraw_model(&content, db)?,
        _ => anyhow::bail!(
            "Unsupported list/model extension '.{}'. Expected .xml (BrickLink), .csv (Rebrickable), or .ldr/.mpd (LDraw).",
            ext
        ),
    };

    Ok((title, items.into_iter().map(ProjectItem::from).collect()))
}

fn parse_bricklink_xml(xml: &str, db: &CatalogDb) -> Result<Vec<InventoryItem>> {
    let mut items = Vec::new();
    for chunk in xml.split("<ITEM>").skip(1) {
        let end = chunk.find("</ITEM>").unwrap_or(chunk.len());
        let block = &chunk[..end];
        let Some(part_id) = extract_xml_tag(block, "ITEMID") else {
            continue;
        };
        let qty: u32 = extract_xml_tag(block, "MINQTY")
            .or_else(|| extract_xml_tag(block, "QTY"))
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        let color_id: i32 = extract_xml_tag(block, "COLOR")
            .and_then(|s| s.parse().ok())
            .unwrap_or(71);

        let part_name = db
            .search_parts(&part_id, 1)
            .ok()
            .and_then(|v| v.into_iter().next())
            .filter(|p| p.part_num.eq_ignore_ascii_case(&part_id))
            .map(|p| p.name)
            .unwrap_or_else(|| format!("Part {}", part_id));

        items.push(InventoryItem {
            ldraw_id: normalize_ldraw_id(&part_id),
            part_num: part_id,
            part_name,
            color: db.get_color(color_id),
            quantity: qty.max(1),
            is_spare: false,
        });
    }
    Ok(items)
}

fn extract_xml_tag(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)?;
    Some(block[start..start + end].trim().to_string())
}

fn parse_rebrickable_csv(csv_text: &str, db: &CatalogDb) -> Result<Vec<InventoryItem>> {
    let mut rdr = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(csv_text.as_bytes());
    let headers: Vec<String> = rdr
        .headers()?
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();

    let part_col = headers
        .iter()
        .position(|h| h == "part" || h == "part_num" || h == "item_no")
        .unwrap_or(0);
    let color_col = headers
        .iter()
        .position(|h| h == "color" || h == "color_id")
        .unwrap_or(1);
    let qty_col = headers
        .iter()
        .position(|h| h == "quantity" || h == "qty")
        .unwrap_or(2);

    let mut items = Vec::new();
    for rec in rdr.records().flatten() {
        let Some(part_num) = rec.get(part_col).map(|s| s.trim()).filter(|s| !s.is_empty()) else {
            continue;
        };
        let color_id: i32 = rec
            .get(color_col)
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(71);
        let qty: u32 = rec
            .get(qty_col)
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(1);

        let part_name = db
            .search_parts(part_num, 1)
            .ok()
            .and_then(|v| v.into_iter().next())
            .filter(|p| p.part_num.eq_ignore_ascii_case(part_num))
            .map(|p| p.name)
            .unwrap_or_else(|| format!("Part {}", part_num));

        items.push(InventoryItem {
            ldraw_id: normalize_ldraw_id(part_num),
            part_num: part_num.to_string(),
            part_name,
            color: db.get_color(color_id),
            quantity: qty.max(1),
            is_spare: false,
        });
    }
    Ok(items)
}

fn parse_ldraw_model(ldr_text: &str, db: &CatalogDb) -> Result<Vec<InventoryItem>> {
    let mut counts: HashMap<(String, i32), u32> = HashMap::new();
    for raw in ldr_text.lines() {
        let tokens: Vec<&str> = raw.split_whitespace().collect();
        if tokens.len() >= 15 && tokens[0] == "1" {
            let color_id: i32 = tokens[1].parse().unwrap_or(71);
            let subfile = tokens[14..].join(" ");
            let lower = subfile.to_lowercase();
            // Skip internal MPD submodel references ending in .ldr
            if lower.ends_with(".dat") {
                let id = normalize_ldraw_id(&subfile);
                *counts.entry((id, color_id)).or_insert(0) += 1;
            }
        }
    }

    let mut items = Vec::new();
    for ((part_id, color_id), qty) in counts {
        let part_name = db
            .search_parts(&part_id, 1)
            .ok()
            .and_then(|v| v.into_iter().next())
            .filter(|p| p.part_num.eq_ignore_ascii_case(&part_id))
            .map(|p| p.name)
            .unwrap_or_else(|| format!("LDraw {}", part_id));

        items.push(InventoryItem {
            ldraw_id: part_id.clone(),
            part_num: part_id,
            part_name,
            color: db.get_color(color_id),
            quantity: qty,
            is_spare: false,
        });
    }
    items.sort_by(|a, b| b.quantity.cmp(&a.quantity).then(a.part_num.cmp(&b.part_num)));
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bricklink_xml_and_rebrickable_csv_and_ldr() {
        let db = CatalogDb::open_in_memory().unwrap();

        let xml = "<INVENTORY><ITEM><ITEMID>3001</ITEMID><COLOR>4</COLOR><MINQTY>6</MINQTY></ITEM></INVENTORY>";
        let xml_items = parse_bricklink_xml(xml, &db).unwrap();
        assert_eq!(xml_items.len(), 1);
        assert_eq!(xml_items[0].part_num, "3001");
        assert_eq!(xml_items[0].quantity, 6);

        let csv_data = "Part,Color,Quantity\n3001,1,4\n3020,14,2\n";
        let csv_items = parse_rebrickable_csv(csv_data, &db).unwrap();
        assert_eq!(csv_items.len(), 2);
        assert_eq!(csv_items[0].quantity, 4);

        let ldr = "0 Demo\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 3001.dat\n";
        let ldr_items = parse_ldraw_model(ldr, &db).unwrap();
        assert_eq!(ldr_items.len(), 1);
        assert_eq!(ldr_items[0].quantity, 2);
    }
}
