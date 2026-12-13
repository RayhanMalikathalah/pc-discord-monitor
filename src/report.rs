use crate::{
    config::Config,
    sensors::{Kind, Sensor},
};
use serde_json::{json, Value};
use std::{error::Error, time::Duration};
use sysinfo::{Disks, System};

fn fmt_uptime(secs: u64) -> String {
    format!("{}d {}h {}m", secs / 86400, (secs % 86400) / 3600, (secs % 3600) / 60)
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / 1_073_741_824.0
}

fn truncate(s: String, max: usize) -> String {
    if s.chars().count() <= max {
        s
    } else {
        s.chars().take(max - 3).collect::<String>() + "..."
    }
}

pub fn host_name(cfg: &Config) -> String {
    if cfg.pc_name.trim().is_empty() {
        System::host_name().unwrap_or_else(|| "PC".into())
    } else {
        cfg.pc_name.trim().to_string()
    }
}

pub fn post(webhook: &str, embed: Value) -> Result<(), Box<dyn Error>> {
    ureq::post(webhook.trim())
        .timeout(Duration::from_secs(10))
        .send_json(json!({ "username": "PC Monitor", "embeds": [embed] }))?;
    Ok(())
}

pub fn send_test(cfg: &Config) -> Result<(), Box<dyn Error>> {
    post(
        &cfg.webhook_url,
        json!({
            "title": format!("Connection test from {}", host_name(cfg)),
            "description": "Webhook is working.",
            "color": 0x3498db
        }),
    )
}

fn sensor_fields(list: &[Sensor]) -> Vec<Value> {
    let mut chips: Vec<&str> = Vec::new();
    for s in list {
        if !chips.contains(&s.chip.as_str()) {
            chips.push(&s.chip);
        }
    }
    let mut fields = Vec::new();
    for chip in chips {
        let mut lines: Vec<String> = list
            .iter()
            .filter(|s| s.chip == chip && s.kind == Kind::Temp)
            .map(|s| format!("🌡️ {}: **{:.0} °C**", s.name, s.value))
            .collect();
        lines.extend(
            list.iter()
                .filter(|s| s.chip == chip && s.kind == Kind::Power)
                .map(|s| format!("⚡ {}: **{:.1} W**", s.name, s.value)),
        );
        let title = if chip == "rapl" { "CPU Power (RAPL)" } else { chip };
        fields.push(json!({
            "name": truncate(title.to_string(), 250),
            "value": truncate(lines.join("\n"), 1000),
            "inline": false
        }));
        if fields.len() >= 15 {
            break;
        }
    }
    fields
}

fn disk_text() -> String {
    let skip_fs = ["tmpfs", "devtmpfs", "squashfs", "overlay", "efivarfs"];
    Disks::new_with_refreshed_list()
        .iter()
        .filter(|d| !skip_fs.contains(&d.file_system().to_string_lossy().as_ref()))
        .map(|d| {
            let total = d.total_space();
            let used = total.saturating_sub(d.available_space());
            format!(
                "{} {:.0}/{:.0} GB",
                d.mount_point().to_string_lossy(),
                gb(used),
                gb(total)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn build(
    cfg: &Config,
    host: &str,
    sys: &System,
    sensors: &Result<(Vec<Sensor>, String), String>,
) -> (Value, Vec<String>) {
    let cpu_name = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .unwrap_or_default();

    let mut fields = vec![
        json!({"name": "CPU", "value": format!("{}\nLoad: **{:.0}%**", cpu_name, sys.global_cpu_info().cpu_usage()), "inline": true}),
        json!({"name": "RAM", "value": format!("**{:.1}/{:.1} GB**", gb(sys.used_memory()), gb(sys.total_memory())), "inline": true}),
        json!({"name": "Uptime", "value": fmt_uptime(System::uptime()), "inline": true}),
        json!({"name": "Disk", "value": truncate(disk_text(), 1000), "inline": false}),
    ];

    let mut alerts: Vec<String> = Vec::new();
    match sensors {
        Ok((list, _)) => {
            if list.is_empty() {
                fields.push(json!({
                    "name": "Sensors",
                    "value": "No temperature or power sensors found on this system.",
                    "inline": false
                }));
            } else {
                fields.extend(sensor_fields(list));
            }
            for s in list {
                if s.kind == Kind::Temp && s.value > cfg.temp_alert_c {
                    alerts.push(format!("🔥 {} {}: {:.0} °C", s.chip, s.name, s.value));
                }
                if s.kind == Kind::Power && s.value > cfg.power_alert_w {
                    alerts.push(format!("⚡ {} {}: {:.1} W", s.chip, s.name, s.value));
                }
            }
        }
        Err(e) => fields.push(json!({
            "name": "Sensors",
            "value": truncate(e.clone(), 1000),
            "inline": false
        })),
    }

    let os = format!(
        "{} {}",
        System::name().unwrap_or_default(),
        System::os_version().unwrap_or_default()
    );
    let embed = json!({
        "title": format!("🖥️ {host}"),
        "description": os,
        "color": 0x2ecc71,
        "fields": fields
    });
    (embed, alerts)
}
