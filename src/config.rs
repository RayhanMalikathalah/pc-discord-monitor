use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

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
            power_alert_w: 150.0,
            alert_cooldown_secs: 300,
            pc_name: String::new(),
            auto_start: false,
        }
    }
}

pub fn default_path() -> PathBuf {
    let mut p = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    p.pop();
    p.push("config.toml");
    p
}

pub fn load(path: &Path) -> Result<Config, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("Invalid config: {e}"))
}

pub fn save(path: &Path, cfg: &Config) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    let text = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn webhook_valid(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("https://discord.com/api/webhooks/")
        || u.starts_with("https://discordapp.com/api/webhooks/")
}
