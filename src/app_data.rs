use directories::ProjectDirs;
use std::path::{Path, PathBuf};

pub fn data_dir() -> PathBuf {
    ProjectDirs::from("com", "Tanka", "Launcher")
        .map(|dirs| dirs.data_local_dir().to_path_buf())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub fn theme_dir() -> PathBuf {
    data_dir().join("Theme")
}

pub fn music_dir() -> PathBuf {
    theme_dir().join("Music")
}

/// Keep user-added files in one per-user data folder and migrate older installs once.
pub fn initialize() -> Result<(), String> {
    let root = data_dir();
    let theme = theme_dir();
    let music = music_dir();
    std::fs::create_dir_all(&theme).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&music).map_err(|e| e.to_string())?;

    let marker = root.join("legacy-theme-migrated");
    if !marker.exists() {
        if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
            let legacy = exe_dir.join("Theme");
            if legacy != theme && legacy.exists() {
                copy_missing_tree(&legacy, &theme)?;
            }
        }
        std::fs::write(marker, b"1").map_err(|e| e.to_string())?;
    }

    let default_theme = theme.join("Winter Snow Maiden.gif");
    if !default_theme.exists() {
        const DEFAULT_THEME: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/Theme/Winter Snow Maiden.gif"));
        std::fs::write(default_theme, DEFAULT_THEME).map_err(|e| e.to_string())?;
    }

    let playlist = music.join("playlist.json");
    if !playlist.exists() {
        const DEFAULT_PLAYLIST: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/default_music_playlist.json"));
        std::fs::write(playlist, DEFAULT_PLAYLIST).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn copy_missing_tree(source: &Path, destination: &Path) -> Result<(), String> {
    let entries = std::fs::read_dir(source).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let from = entry.path();
        let to = destination.join(entry.file_name());
        if from.is_dir() {
            std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
            copy_missing_tree(&from, &to)?;
        } else if !to.exists() {
            std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
