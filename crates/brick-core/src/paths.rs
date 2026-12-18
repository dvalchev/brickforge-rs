use std::path::PathBuf;

/// Local-first storage paths for BrickForge-RS (catalog SQLite DB, LDraw parts, profiles, exports).
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub catalog_db: PathBuf,
    pub ldraw_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub exports_dir: PathBuf,
}

impl AppPaths {
    /// Resolves portable `./data` if present next to the executable or CWD,
    /// otherwise uses the OS standard app data directory.
    pub fn resolve() -> Self {
        let base = if let Ok(custom) = std::env::var("BRICKFORGE_DATA_DIR") {
            PathBuf::from(custom)
        } else if let Ok(cwd) = std::env::current_dir() {
            let local_data = cwd.join("data");
            if local_data.exists() || cwd.join("Cargo.toml").exists() {
                local_data
            } else {
                directories::ProjectDirs::from("edu", "brickforge", "BrickForgeRS")
                    .map(|d| d.data_local_dir().to_path_buf())
                    .unwrap_or(local_data)
            }
        } else {
            PathBuf::from("data")
        };

        Self {
            catalog_db: base.join("catalog.sqlite"),
            ldraw_dir: base.join("ldraw"),
            profiles_dir: base.join("profiles"),
            exports_dir: base.join("exports"),
            data_dir: base,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::create_dir_all(&self.ldraw_dir)?;
        std::fs::create_dir_all(&self.profiles_dir)?;
        std::fs::create_dir_all(&self.exports_dir)?;
        Ok(())
    }
}
