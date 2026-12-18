use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use brick_core::TaggedMesh;

use crate::parser::parse_ldraw_part;
use crate::procedural::generate_procedural_brick;

pub const LDRAW_COMPLETE_ZIP_URL: &str = "https://library.ldraw.org/library/updates/complete.zip";

/// Manages resolution of LDraw `.dat` files from an extracted folder (`parts/`, `p/`),
/// an indexed `complete.zip` (O(1) case-insensitive lookup), or built-in procedural
/// fallback geometry for common starter bricks.
pub struct LDrawLibrary {
    root_dir: PathBuf,
    /// Cached lowercase relative path -> file contents.
    cache: HashMap<String, String>,
    /// Open ZIP archive handle + lowercase relative key -> exact ZIP entry name.
    zip_archive: Option<zip::ZipArchive<File>>,
    zip_index: HashMap<String, String>,
}

impl LDrawLibrary {
    pub fn open(ldraw_dir: &Path) -> Self {
        let mut zip_archive = None;
        let mut zip_index = HashMap::new();

        let zip_candidate = ldraw_dir.join("complete.zip");
        if zip_candidate.is_file() {
            if let Ok(file) = File::open(&zip_candidate) {
                if let Ok(archive) = zip::ZipArchive::new(file) {
                    // Two-pass ZIP indexing: index `p/48/` high-resolution 48-sided primitives FIRST
                    // so studs, cylinders, discs, and rings render and print smoothly instead of 16-sided.
                    let mut entries: Vec<(String, String)> = Vec::with_capacity(archive.len());
                    for i in 0..archive.len() {
                        if let Some(name) = archive.name_for_index(i) {
                            let lower = name.replace('\\', "/").to_lowercase();
                            if lower.ends_with(".dat") || lower.ends_with(".ldr") {
                                entries.push((lower, name.to_string()));
                            }
                        }
                    }

                    // Pass 1: High-res 48-sided primitives (`ldraw/p/48/` or `p/48/`)
                    for (lower, exact) in &entries {
                        for hi_prefix in ["ldraw/p/48/", "p/48/"] {
                            if let Some(rel) = lower.strip_prefix(hi_prefix) {
                                zip_index.insert(rel.to_string(), exact.clone());
                                zip_index.insert(format!("48/{}", rel), exact.clone());
                            }
                        }
                    }

                    // Pass 2: Standard parts, subparts, and primitives (SKIP p/8/ low-poly 8-sided!)
                    for (lower, exact) in entries {
                        if lower.contains("/p/8/") || lower.starts_with("p/8/") {
                            continue;
                        }
                        for prefix in [
                            "ldraw/parts/",
                            "ldraw/p/",
                            "ldraw/unofficial/parts/",
                            "ldraw/unofficial/p/",
                            "parts/",
                            "p/",
                        ] {
                            if let Some(rel) = lower.strip_prefix(prefix) {
                                zip_index.entry(rel.to_string()).or_insert_with(|| exact.clone());
                            }
                        }
                        if let Some(base) = lower.rsplit('/').next() {
                            zip_index.entry(base.to_string()).or_insert(exact);
                        }
                    }
                    zip_archive = Some(archive);
                }
            }
        }

        Self {
            root_dir: ldraw_dir.to_path_buf(),
            cache: HashMap::new(),
            zip_archive,
            zip_index,
        }
    }

    pub fn is_installed(&self) -> bool {
        self.root_dir.join("parts").exists()
            || self.root_dir.join("ldraw").join("parts").exists()
            || !self.zip_index.is_empty()
    }

    pub fn indexed_part_count(&self) -> usize {
        self.zip_index.len()
    }

    /// Resolves raw LDraw text for a file reference (e.g. `"3001.dat"`, `"s\\3001s01.dat"`, `"stud.dat"`).
    pub fn load_text(&mut self, reference: &str) -> Option<String> {
        let normalized = reference.trim().replace('\\', "/").to_lowercase();
        let with_ext = if normalized.ends_with(".dat") || normalized.ends_with(".ldr") {
            normalized
        } else {
            format!("{}.dat", normalized)
        };
        // Upgrade explicit 8-sided low-poly primitive references (`8/4-4cyli.dat`) to 48-sided hi-res
        let lookup_key = if let Some(rest) = with_ext.strip_prefix("8/") {
            let hi = format!("48/{}", rest);
            if self.zip_index.contains_key(&hi) {
                hi
            } else {
                rest.to_string()
            }
        } else {
            with_ext.clone()
        };

        if let Some(cached) = self.cache.get(&lookup_key) {
            return Some(cached.clone());
        }

        // 1. O(1) indexed lookup inside complete.zip
        if let Some(entry_name) = self
            .zip_index
            .get(&lookup_key)
            .or_else(|| {
                lookup_key
                    .rsplit('/')
                    .next()
                    .and_then(|b| self.zip_index.get(b))
            })
            .cloned()
        {
            if let Some(archive) = &mut self.zip_archive {
                if let Ok(mut entry) = archive.by_name(&entry_name) {
                    let mut text = String::new();
                    if entry.read_to_string(&mut text).is_ok() {
                        self.cache.insert(lookup_key, text.clone());
                        return Some(text);
                    }
                }
            }
        }

        // 2. Search extracted filesystem directories
        let search_roots = [self.root_dir.clone(), self.root_dir.join("ldraw")];
        let subdirs = [
            "",
            "parts",
            "p",
            "p/48",
            "parts/s",
            "Unofficial/parts",
            "Unofficial/p",
        ];

        for base in &search_roots {
            for sub in &subdirs {
                let candidate = if sub.is_empty() {
                    base.join(&with_ext)
                } else {
                    base.join(sub).join(&with_ext)
                };
                if candidate.is_file() {
                    if let Ok(text) = std::fs::read_to_string(&candidate) {
                        self.cache.insert(with_ext, text.clone());
                        return Some(text);
                    }
                }
            }
        }

        None
    }

    /// Loads and tessellates an LDraw part into a semantically tagged 3D mesh (in mm, Z-up).
    /// Falls back to procedural starter geometry if the LDraw library is not yet downloaded.
    pub fn load_part_mesh(&mut self, ldraw_id: &str) -> Result<TaggedMesh> {
        let clean = ldraw_id.trim().trim_end_matches(".dat").to_lowercase();
        let filename = format!("{}.dat", clean);

        if self.load_text(&filename).is_some() {
            let mut mesh = parse_ldraw_part(self, &filename)?;
            if !mesh.is_empty() {
                mesh.center_on_build_plate();
                return Ok(mesh);
            }
        }

        if let Some(mut proc_mesh) = generate_procedural_brick(&clean) {
            proc_mesh.center_on_build_plate();
            return Ok(proc_mesh);
        }

        anyhow::bail!(
            "No 3D LDraw geometry found for part '{}'. Click 'Download LDraw Library' to unlock 20,000+ parts.",
            ldraw_id
        )
    }

    /// Fast O(1) check whether 3D geometry exists for `ldraw_id` (without parsing the mesh).
    pub fn has_part(&mut self, ldraw_id: &str) -> bool {
        let clean = ldraw_id.trim().trim_end_matches(".dat").to_lowercase();
        let filename = format!("{}.dat", clean);
        if self.zip_index.contains_key(&filename) {
            return true;
        }
        if generate_procedural_brick(&clean).is_some() {
            return true;
        }
        // Check extracted folder only if present
        if self.root_dir.join("parts").exists() || self.root_dir.join("ldraw").join("parts").exists() {
            return self.load_text(&filename).is_some();
        }
        false
    }
}

/// Downloads the official LDraw `complete.zip` (CC BY 4.0) into `ldraw_dir/complete.zip`
/// atomically (writes to `.part` then renames on success).
pub fn download_ldraw_library<F>(ldraw_dir: &Path, mut on_progress: F) -> Result<PathBuf>
where
    F: FnMut(&str, f32),
{
    std::fs::create_dir_all(ldraw_dir)?;
    let tmp = ldraw_dir.join("complete.zip.part");
    let dest = ldraw_dir.join("complete.zip");
    on_progress("Connecting to library.ldraw.org...", 0.05);

    let client = reqwest::blocking::Client::builder()
        .user_agent("BrickForge-RS/0.1 (Educational)")
        .timeout(std::time::Duration::from_secs(300))
        .build()?;
    let mut resp = client
        .get(LDRAW_COMPLETE_ZIP_URL)
        .send()
        .context("Failed to connect to library.ldraw.org")?
        .error_for_status()
        .context("HTTP error downloading LDraw complete.zip")?;

    let total = resp.content_length().unwrap_or(0);
    let mut out = File::create(&tmp)?;
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    loop {
        let n = resp.read(&mut buf)?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut out, &buf[..n])?;
        downloaded += n as u64;
        if total > 0 {
            let frac = 0.05 + 0.90 * (downloaded as f32 / total as f32);
            on_progress(
                &format!(
                    "Downloading LDraw complete.zip ({:.1} / {:.1} MB)...",
                    downloaded as f32 / 1_048_576.0,
                    total as f32 / 1_048_576.0
                ),
                frac,
            );
        }
    }
    drop(out);
    std::fs::rename(&tmp, &dest)?;
    on_progress("Official LDraw library ready!", 1.0);
    Ok(dest)
}
