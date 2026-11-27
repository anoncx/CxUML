use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const RECENT: usize = 8;

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: i32,
    pub recent: Vec<PathBuf>,
    #[serde(default = "yes")]
    pub grid: bool,
    #[serde(default = "yes")]
    pub snap: bool,
    #[serde(default = "yes")]
    pub minimap: bool,
    pub compact_tools: bool,
    pub modern: bool,
    pub ai_access: bool,
    #[serde(default = "yes")]
    pub left_open: bool,
    #[serde(default = "yes")]
    pub right_open: bool,
    pub left_size: f32,
    pub right_size: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: 0,
            recent: Vec::new(),
            grid: true,
            snap: true,
            minimap: true,
            compact_tools: false,
            modern: false,
            ai_access: false,
            left_open: true,
            right_open: true,
            left_size: 250.0,
            right_size: 300.0,
        }
    }
}

fn file() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("cxuml").join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(f) = file() else { return };
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(f, s);
        }
    }

    pub fn remember(&mut self, path: &Path) {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(RECENT);
        self.save();
    }

    pub fn existing_recent(&self) -> Vec<PathBuf> {
        self.recent.iter().filter(|p| p.exists()).cloned().collect()
    }
}
