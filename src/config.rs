use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

pub const DEFAULT_CONFIG: &str = r#"# gpui-toolkit

# Summon the launcher from any application.
# Modifiers: ctrl, alt, shift, super.
#   alt is Option on macOS. super is the Windows key, or Command on macOS.
# Keys: space, enter, tab, escape, a-z, 0-9, f1-f12,
#       up, down, left, right, minus, equal, comma, period,
#       slash, backslash, semicolon, quote.
# At least one modifier is required.
hotkey = "ctrl+alt+space"

# After a result is copied, type Ctrl+V (Command+V on macOS) into the
# previously focused application. Ctrl+Enter copies without pasting.
paste_on_select = true
"#;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default = "default_hotkey")]
    pub hotkey: String,
    #[serde(default = "default_paste")]
    pub paste_on_select: bool,
}

fn default_hotkey() -> String {
    "ctrl+alt+space".to_string()
}

fn default_paste() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: default_hotkey(),
            paste_on_select: default_paste(),
        }
    }
}

pub struct LoadedConfig {
    pub config: Config,
    pub config_path: PathBuf,
    pub clipboard_path: PathBuf,
}

impl Config {
    pub fn load() -> LoadedConfig {
        let config_path = config_file();
        let clipboard_path = clipboard_file();
        let config = read_or_create(&config_path);
        LoadedConfig {
            config,
            config_path,
            clipboard_path,
        }
    }
}

fn read_or_create(path: &Path) -> Config {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                eprintln!("could not create {}: {err}", parent.display());
                return Config::default();
            }
        }
        if let Err(err) = fs::write(path, DEFAULT_CONFIG) {
            eprintln!("could not write {}: {err}", path.display());
        }
        return Config::default();
    }

    match fs::read_to_string(path) {
        Ok(text) => match toml::from_str(&text) {
            Ok(config) => config,
            Err(err) => {
                eprintln!("could not parse {}: {err}", path.display());
                Config::default()
            }
        },
        Err(err) => {
            eprintln!("could not read {}: {err}", path.display());
            Config::default()
        }
    }
}

fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("dev", "gpui-toolkit", "gpui-toolkit")
}

fn config_file() -> PathBuf {
    project_dirs()
        .map(|dirs| dirs.config_dir().join("config.toml"))
        .unwrap_or_else(|| PathBuf::from("gpui-toolkit-config.toml"))
}

fn clipboard_file() -> PathBuf {
    project_dirs()
        .map(|dirs| dirs.data_dir().join("clipboard.json"))
        .unwrap_or_else(|| PathBuf::from("gpui-toolkit-clipboard.json"))
}
