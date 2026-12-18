use anyhow::{Context, Result};
use brick_core::{BrickColor, InventoryItem, PartSummary, SetSummary};
use serde::Deserialize;

use crate::db::{normalize_ldraw_id, normalize_set_num};

const API_BASE: &str = "https://rebrickable.com/api/v3/lego";

/// Optional live Rebrickable API v3 client for querying brand-new sets, MOCs,
/// and exact `external_ids.LDraw` cross-references.
pub struct RebrickableApiClient {
    api_key: String,
    http: reqwest::blocking::Client,
}

#[derive(Deserialize)]
struct Paginated<T> {
    next: Option<String>,
    results: Vec<T>,
}

#[derive(Deserialize)]
struct ApiSet {
    set_num: String,
    name: String,
    year: i32,
    theme_id: i32,
    num_parts: i32,
    set_img_url: Option<String>,
}

#[derive(Deserialize)]
struct ApiExternalIds {
    #[serde(rename = "LDraw", default)]
    ldraw: Vec<String>,
}

#[derive(Deserialize)]
struct ApiPart {
    part_num: String,
    name: String,
    part_cat_id: i32,
    #[serde(default)]
    part_material: Option<String>,
    #[serde(default)]
    external_ids: Option<ApiExternalIds>,
}

#[derive(Deserialize)]
struct ApiColor {
    id: i32,
    name: String,
    rgb: String,
    is_trans: bool,
}

#[derive(Deserialize)]
struct ApiInvPart {
    part: ApiPart,
    color: ApiColor,
    quantity: u32,
    is_spare: bool,
}

impl RebrickableApiClient {
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        let http = reqwest::blocking::Client::builder()
            .user_agent("BrickForge-RS/0.1 (Educational)")
            .build()?;
        Ok(Self {
            api_key: api_key.into(),
            http,
        })
    }

    pub fn from_env() -> Option<Self> {
        let key = std::env::var("REBRICKABLE_API_KEY").ok()?;
        if key.trim().is_empty() {
            return None;
        }
        Self::new(key).ok()
    }

    fn auth_header(&self) -> String {
        format!("key {}", self.api_key.trim())
    }

    pub fn search_sets(&self, query: &str, page_size: usize) -> Result<Vec<SetSummary>> {
        let url = format!("{}/sets/", API_BASE);
        let resp: Paginated<ApiSet> = self
            .http
            .get(&url)
            .header("Authorization", self.auth_header())
            .query(&[("search", query), ("page_size", &page_size.to_string())])
            .send()?
            .error_for_status()?
            .json()?;

        Ok(resp
            .results
            .into_iter()
            .map(|s| SetSummary {
                set_num: s.set_num,
                name: s.name,
                year: s.year,
                theme_id: s.theme_id,
                num_parts: s.num_parts,
                img_url: s.set_img_url,
            })
            .collect())
    }

    pub fn search_parts(&self, query: &str, page_size: usize) -> Result<Vec<PartSummary>> {
        let url = format!("{}/parts/", API_BASE);
        let resp: Paginated<ApiPart> = self
            .http
            .get(&url)
            .header("Authorization", self.auth_header())
            .query(&[("search", query), ("page_size", &page_size.to_string())])
            .send()?
            .error_for_status()?
            .json()?;

        Ok(resp
            .results
            .into_iter()
            .map(|p| {
                let ldraw_id = p
                    .external_ids
                    .and_then(|e| e.ldraw.into_iter().next())
                    .map(|id| normalize_ldraw_id(&id));
                PartSummary {
                    part_num: p.part_num,
                    name: p.name,
                    part_cat_id: p.part_cat_id,
                    part_material: p.part_material.unwrap_or_else(|| "Plastic".into()),
                    ldraw_id,
                }
            })
            .collect())
    }

    /// Fetches all pages of a set's parts inventory (unlimited pieces).
    pub fn fetch_set_inventory(&self, set_num: &str) -> Result<Vec<InventoryItem>> {
        let norm = normalize_set_num(set_num);
        let mut next_url = Some(format!("{}/sets/{}/parts/?page_size=500", API_BASE, norm));
        let mut items = Vec::new();

        while let Some(url) = next_url {
            let resp: Paginated<ApiInvPart> = self
                .http
                .get(&url)
                .header("Authorization", self.auth_header())
                .send()
                .with_context(|| format!("Failed to fetch {}", url))?
                .error_for_status()?
                .json()?;

            for row in resp.results {
                let ldraw_id = row
                    .part
                    .external_ids
                    .and_then(|e| e.ldraw.into_iter().next())
                    .unwrap_or_else(|| row.part.part_num.clone());
                items.push(InventoryItem {
                    part_num: row.part.part_num,
                    part_name: row.part.name,
                    ldraw_id: normalize_ldraw_id(&ldraw_id),
                    color: BrickColor {
                        id: row.color.id,
                        name: row.color.name,
                        rgb: row.color.rgb,
                        is_trans: row.color.is_trans,
                    },
                    quantity: row.quantity,
                    is_spare: row.is_spare,
                });
            }
            next_url = resp.next;
        }
        Ok(items)
    }
}
