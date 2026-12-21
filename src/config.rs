use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Channel {
    #[default]
    Nightly,
    Latest,
}

impl Channel {
    pub fn manifest_url(self) -> &'static str {
        match self {
            Channel::Nightly => {
                "https://github.com/OpenKingpin/openkp/releases/download/nightly/version.json"
            }
            Channel::Latest => {
                "https://github.com/OpenKingpin/openkp/releases/latest/download/version.json"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Renderer {
    #[default]
    Vulkan,
    OpenGL,
}

impl Renderer {
    pub fn r_backend_value(self) -> &'static str {
        match self {
            Renderer::Vulkan => "vulkan",
            Renderer::OpenGL => "gl",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub channel: Channel,
    pub renderer: Renderer,
    pub kingpin_dir: String,
    pub installed_revision: u64,
    pub installed_version: String,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        let detected = detect_kingpin_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        Self {
            channel: Channel::Nightly,
            renderer: Renderer::Vulkan,
            kingpin_dir: detected,
            installed_revision: 0,
            installed_version: String::new(),
        }
    }
}

fn project_dirs() -> Option<ProjectDirs> {
    ProjectDirs::from("org", "OpenKingpin", "openkp-launcher")
}

pub fn config_path() -> PathBuf {
    if let Some(dirs) = project_dirs() {
        dirs.config_dir().join("config.json")
    } else {
        PathBuf::from("openkp-launcher.json")
    }
}

pub fn client_binary_name() -> &'static str {
    if cfg!(windows) {
        "openkp.exe"
    } else {
        "openkp"
    }
}

/// Returns the path where the OpenKP client binary should live.
/// Prefers a binary next to the launcher (portable mode) if already present or writable,
/// otherwise uses the OS local data directory.
pub fn client_binary_path() -> PathBuf {
    let bin_name = client_binary_name();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(bin_name);
            if sibling.exists() {
                return sibling;
            }
        }
    }
    if let Some(dirs) = project_dirs() {
        return dirs.data_local_dir().join(bin_name);
    }
    PathBuf::from(bin_name)
}

pub fn load_config() -> LauncherConfig {
    let path = config_path();
    let Ok(bytes) = fs::read(&path) else {
        return LauncherConfig::default();
    };
    let mut cfg: LauncherConfig = serde_json::from_slice(&bytes).unwrap_or_default();
    if cfg.kingpin_dir.is_empty() {
        if let Some(detected) = detect_kingpin_dir() {
            cfg.kingpin_dir = detected.to_string_lossy().into_owned();
        }
    }
    cfg
}

pub fn save_config(cfg: &LauncherConfig) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(&path, json);
    }
}

pub fn is_valid_kingpin_dir(path_str: &str) -> bool {
    let trimmed = path_str.trim();
    if trimmed.is_empty() {
        return false;
    }
    let p = Path::new(trimmed);
    p.join("main").is_dir() || p.join("MAIN").is_dir()
}

pub fn detect_kingpin_dir() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if cfg!(windows) {
        for base in [
            r"C:\Program Files (x86)\Steam\steamapps\common\Kingpin",
            r"C:\Program Files\Steam\steamapps\common\Kingpin",
            r"C:\GOG Games\Kingpin",
            r"C:\Program Files (x86)\GOG Galaxy\Games\Kingpin",
            r"C:\Kingpin",
        ] {
            candidates.push(PathBuf::from(base));
        }
    } else if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        candidates.push(home.join(".steam/steam/steamapps/common/Kingpin"));
        candidates.push(home.join(".local/share/Steam/steamapps/common/Kingpin"));
        candidates.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Kingpin"));
        candidates.push(home.join("GOG Games/Kingpin"));
        candidates.push(home.join("Games/Kingpin"));
    }

    candidates
        .into_iter()
        .find(|p| p.join("main").is_dir() || p.join("MAIN").is_dir())
}
