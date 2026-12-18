use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

/// Searches common Windows/macOS/Linux installation locations for Snapmaker Orca
/// (falling back to OrcaSlicer if Snapmaker Orca is not found).
pub fn find_snapmaker_orca() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        candidates.push(PathBuf::from(r"C:\Program Files\Snapmaker_Orca\snapmaker-orca.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files\Snapmaker Orca\snapmaker-orca.exe"));
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(&local).join(r"Programs\Snapmaker_Orca\snapmaker-orca.exe"));
            candidates.push(PathBuf::from(&local).join(r"Programs\Snapmaker Orca\snapmaker-orca.exe"));
        }
        candidates.push(PathBuf::from(r"C:\Program Files\OrcaSlicer\orca-slicer.exe"));
    }

    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/Applications/Snapmaker Orca.app/Contents/MacOS/Snapmaker Orca"));
        candidates.push(PathBuf::from("/Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer"));
    }

    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/bin/snapmaker-orca"));
        candidates.push(PathBuf::from("/usr/local/bin/snapmaker-orca"));
        candidates.push(PathBuf::from("/usr/bin/orca-slicer"));
    }

    candidates.into_iter().find(|p| p.is_file())
}

/// Launches Snapmaker Orca with the given `.3mf` or `.stl` file path.
pub fn open_in_snapmaker_orca(file_path: &Path) -> Result<PathBuf> {
    let exe = find_snapmaker_orca().context(
        "Snapmaker Orca executable not found. Please open the exported .3mf file manually in Snapmaker Orca.",
    )?;
    Command::new(&exe)
        .arg(file_path)
        .spawn()
        .with_context(|| format!("Failed to launch {}", exe.display()))?;
    Ok(exe)
}
