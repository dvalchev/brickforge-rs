use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

struct LoadedThumb {
    key: String,
    rgba: Option<(usize, usize, Vec<u8>)>,
}

/// Non-blocking, disk-cached thumbnail loader for Rebrickable set images.
pub struct ThumbnailCache {
    cache_dir: PathBuf,
    textures: HashMap<String, Option<TextureHandle>>,
    in_flight: HashSet<String>,
    tx: Sender<LoadedThumb>,
    rx: Receiver<LoadedThumb>,
}

impl ThumbnailCache {
    pub fn new(cache_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&cache_dir);
        let (tx, rx) = mpsc::channel();
        Self {
            cache_dir,
            textures: HashMap::new(),
            in_flight: HashSet::new(),
            tx,
            rx,
        }
    }

    /// Drains finished background thumbnail decodes and uploads them as egui textures.
    /// Returns `true` if any texture arrived (so the caller can repaint).
    pub fn poll(&mut self, ctx: &egui::Context) -> bool {
        let mut updated = false;
        while let Ok(item) = self.rx.try_recv() {
            self.in_flight.remove(&item.key);
            let handle = item.rgba.map(|(w, h, bytes)| {
                let img = ColorImage::from_rgba_unmultiplied([w, h], &bytes);
                ctx.load_texture(format!("thumb_{}", item.key), img, TextureOptions::LINEAR)
            });
            self.textures.insert(item.key, handle);
            updated = true;
        }
        updated
    }

    pub fn is_busy(&self) -> bool {
        !self.in_flight.is_empty()
    }

    /// Returns a ready `TextureHandle` if loaded, or queues an async disk/HTTP fetch.
    pub fn get_or_fetch(&mut self, key: &str, url: Option<&str>) -> Option<&TextureHandle> {
        if self.textures.contains_key(key) {
            return self.textures.get(key).and_then(|o| o.as_ref());
        }
        let url = url?.trim();
        if url.is_empty() || !url.starts_with("http") {
            return None;
        }
        if self.in_flight.len() >= 12 || !self.in_flight.insert(key.to_string()) {
            return None;
        }

        let key_owned = key.to_string();
        let url_owned = url.to_string();
        let file_path = self.cache_dir.join(format!("{}.img", sanitize_key(key)));
        let tx = self.tx.clone();

        std::thread::spawn(move || {
            let bytes = if file_path.is_file() {
                fs::read(&file_path).ok()
            } else {
                let client = reqwest::blocking::Client::builder()
                    .timeout(Duration::from_secs(12))
                    .user_agent("Mozilla/5.0 BrickForge-RS/0.1")
                    .build()
                    .ok();
                let fetched = client
                    .and_then(|c| c.get(&url_owned).send().ok())
                    .filter(|r| r.status().is_success())
                    .and_then(|r| r.bytes().ok())
                    .map(|b| b.to_vec());
                if let Some(ref data) = fetched {
                    let _ = fs::write(&file_path, data);
                }
                fetched
            };

            let rgba = bytes.and_then(|data| decode_thumb(&data, 320));
            let _ = tx.send(LoadedThumb {
                key: key_owned,
                rgba,
            });
        });

        None
    }
}

fn decode_thumb(bytes: &[u8], max_dim: u32) -> Option<(usize, usize, Vec<u8>)> {
    let img = image::load_from_memory(bytes).ok()?;
    let resized = if img.width() > max_dim || img.height() > max_dim {
        img.thumbnail(max_dim, max_dim)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w as usize, h as usize, rgba.into_raw()))
}

fn sanitize_key(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}
