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

/// Returns OpenKP's user directory, matching the client:
/// - Linux/macOS: `$HOME/.openkp`
/// - Windows: `%APPDATA%\OpenKP`
pub fn openkp_home_dir() -> PathBuf {
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("OpenKP");
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(profile).join(".openkp");
        }
    } else if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".openkp");
    }
    PathBuf::from(".openkp")
}

/// Ensures the `.openkp` (or `%APPDATA%\OpenKP`) directory exists.
pub fn ensure_openkp_home_dir() -> PathBuf {
    let dir = openkp_home_dir();
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    openkp_home_dir().join("launcher").join("config.json")
}

pub fn basedir_file_path() -> PathBuf {
    openkp_home_dir().join("basedir")
}

pub fn client_binary_name() -> &'static str {
    if cfg!(windows) {
        "openkp.exe"
    } else {
        "openkp"
    }
}

/// Returns the path where the OpenKP client binary should live.
/// Prefers a binary next to the launcher (portable mode) if already present,
/// otherwise uses the `.openkp` / `%APPDATA%\OpenKP` directory.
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
    openkp_home_dir().join(bin_name)
}

pub fn load_config() -> LauncherConfig {
    ensure_openkp_home_dir();
    let path = config_path();
    let mut cfg: LauncherConfig = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => LauncherConfig::default(),
    };

    if cfg.kingpin_dir.is_empty() {
        if let Ok(saved) = fs::read_to_string(basedir_file_path()) {
            let trimmed = saved.trim();
            if is_valid_kingpin_dir(trimmed) {
                cfg.kingpin_dir = trimmed.to_string();
            }
        }
    }
    if cfg.kingpin_dir.is_empty() {
        if let Some(detected) = detect_kingpin_dir() {
            cfg.kingpin_dir = detected.to_string_lossy().into_owned();
        }
    }
    cfg
}

pub fn save_config(cfg: &LauncherConfig) {
    ensure_openkp_home_dir();
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(&path, json);
    }
    if is_valid_kingpin_dir(&cfg.kingpin_dir) {
        let _ = fs::write(basedir_file_path(), format!("{}\n", cfg.kingpin_dir.trim()));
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
