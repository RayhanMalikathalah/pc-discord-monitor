use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub webhook_url: String,
    pub source: String,
    pub lhm_url: String,
    pub interval_secs: u64,
    pub temp_alert_c: f64,
    pub power_alert_w: f64,
    pub alert_cooldown_secs: u64,
    pub pc_name: String,
    pub auto_start: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            webhook_url: String::new(),
            source: "coretemp".into(),
            lhm_url: "http://localhost:8085/data.json".into(),
            interval_secs: 60,
            temp_alert_c: 85.0,
            power_alert_w: 200.0,
            alert_cooldown_secs: 300,
            pc_name: String::new(),
            auto_start: false,
        }
    }
}

pub fn path() -> PathBuf {
    let mut p = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    p.pop();
    p.push("config.toml");
    p
}

pub fn load() -> Config {
    fs::read_to_string(path())
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(cfg: &Config) -> Result<(), String> {
    let text = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path(), text).map_err(|e| e.to_string())
}

pub fn webhook_valid(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("https://discord.com/api/webhooks/")
        || u.starts_with("https://discordapp.com/api/webhooks/")
}
