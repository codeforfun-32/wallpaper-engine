use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Config {
    pub file: String,
    pub enabled: bool,
    pub fit: i32,
    pub speed: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub hue: f32,
    pub volume: f32,
    pub pause_covered: bool,
    pub pause_battery: bool,
    pub autostart: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            file: String::new(), enabled: false, fit: 0, speed: 100.0,
            brightness: 0.0, contrast: 0.0, saturation: 0.0, hue: 0.0, volume: 0.0,
            pause_covered: true, pause_battery: false, autostart: false,
        }
    }
}

fn path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("wallpaper_engine").join("config.json")
}

/// None means the file exists but could not be read (for example, half written).
pub fn try_load() -> Option<Config> {
    match std::fs::read_to_string(path()) {
        Ok(text) => serde_json::from_str(&text).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Config::default()),
        Err(_) => None,
    }
}

pub fn save(c: &Config) -> std::io::Result<()> {
    let p = path();
    std::fs::create_dir_all(p.parent().unwrap())?;
    std::fs::write(p, serde_json::to_string_pretty(c)?)
}
