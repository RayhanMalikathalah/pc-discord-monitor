use crate::config::Config;
use crate::coretemp;
use serde_json::{json, Value};
use std::{
    error::Error,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread::sleep,
    time::{Duration, Instant},
};
use sysinfo::{Disks, System};

pub type Log = Arc<Mutex<Vec<String>>>;
static START: OnceLock<Instant> = OnceLock::new();

pub fn log(l: &Log, msg: impl AsRef<str>) {
    let s = START.get_or_init(Instant::now).elapsed().as_secs();
    let line = format!(
        "[{:02}:{:02}:{:02}] {}",
        s / 3600,
        (s % 3600) / 60,
        s % 60,
        msg.as_ref()
    );
    if let Ok(mut g) = l.lock() {
        g.push(line);
        let n = g.len();
        if n > 300 {
            g.drain(0..n - 300);
        }
    }
}

pub struct Reading {
    pub hardware: String,
    pub category: String,
    pub name: String,
    pub text: String,
    pub num: f64,
}

const CATEGORIES: [&str; 5] = ["Temperatures", "Powers", "Load", "Fans", "Clocks"];

fn parse_num(s: &str) -> f64 {
    s.split_whitespace()
        .next()
        .unwrap_or("")
        .replace(',', ".")
        .parse()
        .unwrap_or(f64::NAN)
}

fn walk(node: &Value, hw: &str, cat: &str, out: &mut Vec<Reading>) {
    let text = node["Text"].as_str().unwrap_or("");
    let children = node["Children"].as_array();
    let has_children = children.map_or(false, |c| !c.is_empty());

    let (mut hw_now, mut cat_now) = (hw.to_string(), cat.to_string());
    if has_children {
        if CATEGORIES.contains(&text) {
            cat_now = text.to_string();
        } else if cat.is_empty() {
            hw_now = text.to_string();
        }
    } else if !cat.is_empty() {
        let value = node["Value"].as_str().unwrap_or("");
        if !value.is_empty() {
            out.push(Reading {
                hardware: hw.to_string(),
                category: cat.to_string(),
                name: text.to_string(),
                text: value.to_string(),
                num: parse_num(value),
            });
        }
    }
    if let Some(ch) = children {
        for c in ch {
            walk(c, &hw_now, &cat_now, out);
        }
    }
}

fn fetch_sensors(url: &str) -> Result<Vec<Reading>, Box<dyn Error>> {
    let tree: Value = ureq::get(url)
        .timeout(Duration::from_secs(5))
        .call()?
        .into_json()?;
    let mut out = Vec::new();
    walk(&tree, "", "", &mut out);
    Ok(out)
}

fn fmt_uptime(secs: u64) -> String {
    format!("{}h {}j {}m", secs / 86400, (secs % 86400) / 3600, (secs % 3600) / 60)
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

fn sensor_fields(readings: &[Reading]) -> Vec<Value> {
    let mut hws: Vec<&str> = Vec::new();
    for r in readings {
        if (r.category == "Temperatures" || r.category == "Powers")
            && !hws.contains(&r.hardware.as_str())
        {
            hws.push(&r.hardware);
        }
    }
    let mut fields = Vec::new();
    for hw in hws {
        let mut lines = Vec::new();
        for r in readings.iter().filter(|r| r.hardware == hw) {
            let icon = match r.category.as_str() {
                "Temperatures" => "🌡️",
                "Powers" => "⚡",
                _ => continue,
            };
            lines.push(format!("{} {}: **{}**", icon, r.name, r.text));
        }
        fields.push(json!({
            "name": truncate(hw.to_string(), 250),
            "value": truncate(lines.join("\n"), 1000),
            "inline": false
        }));
        if fields.len() >= 15 {
            break;
        }
    }
    fields
}

pub fn post(webhook: &str, embed: Value) -> Result<(), Box<dyn Error>> {
    ureq::post(webhook.trim())
        .timeout(Duration::from_secs(10))
        .send_json(json!({ "username": "PC Monitor", "embeds": [embed] }))?;
    Ok(())
}

pub fn send_test(cfg: &Config) -> Result<(), Box<dyn Error>> {
    let host = host_name(cfg);
    post(
        &cfg.webhook_url,
        json!({
            "title": format!("Tes koneksi dari {host}"),
            "description": "Webhook berfungsi.",
            "color": 0x3498db
        }),
    )
}

fn host_name(cfg: &Config) -> String {
    if cfg.pc_name.trim().is_empty() {
        System::host_name().unwrap_or_else(|| "PC".into())
    } else {
        cfg.pc_name.trim().to_string()
    }
}

fn read_sensors(cfg: &Config) -> Result<(Vec<Reading>, String), String> {
    let lhm = || {
        fetch_sensors(&cfg.lhm_url)
            .map(|r| (r, "LibreHardwareMonitor".to_string()))
            .map_err(|e| format!("LibreHardwareMonitor tidak terjangkau: {e}"))
    };
    match cfg.source.as_str() {
        "lhm" => lhm(),
        "auto" => coretemp::read().or_else(|e1| lhm().map_err(|e2| format!("{e1} | {e2}"))),
        _ => coretemp::read(),
    }
}

pub fn run(cfg: Config, stop: Arc<AtomicBool>, lg: Log) {
    let mut sys = System::new_all();
    sleep(Duration::from_millis(500));
    let host = host_name(&cfg);
    log(&lg, format!("Monitoring '{host}' dimulai, interval {} detik.", cfg.interval_secs));
    let mut last_alert: Option<Instant> = None;
    let mut diag_logged = false;

    while !stop.load(Ordering::Relaxed) {
        sys.refresh_all();
        let sensors = read_sensors(&cfg);

        let cpu_name = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_default();
        let disks = Disks::new_with_refreshed_list();
        let disk_text = disks
            .iter()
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
            .join("\n");

        let mut fields = vec![
            json!({"name": "CPU", "value": format!("{}\nLoad: **{:.0}%**", cpu_name, sys.global_cpu_info().cpu_usage()), "inline": true}),
            json!({"name": "RAM", "value": format!("**{:.1}/{:.1} GB**", gb(sys.used_memory()), gb(sys.total_memory())), "inline": true}),
            json!({"name": "Uptime", "value": fmt_uptime(System::uptime()), "inline": true}),
            json!({"name": "Disk", "value": truncate(disk_text, 1000), "inline": false}),
        ];

        let mut alerts: Vec<String> = Vec::new();
        match &sensors {
            Ok((list, diag)) => {
                if !diag_logged {
                    let t = list.iter().filter(|r| r.category == "Temperatures").count();
                    let w = list.iter().filter(|r| r.category == "Powers").count();
                    log(&lg, format!("{diag} | suhu: {t}, daya: {w}"));
                    diag_logged = true;
                }
                fields.extend(sensor_fields(list));
                for r in list {
                    if r.num.is_nan() {
                        continue;
                    }
                    if r.category == "Temperatures" && r.num > cfg.temp_alert_c {
                        alerts.push(format!("🔥 {} {}: {}", r.hardware, r.name, r.text));
                    }
                    if r.category == "Powers" && r.num > cfg.power_alert_w {
                        alerts.push(format!("⚡ {} {}: {}", r.hardware, r.name, r.text));
                    }
                }
            }
            Err(e) => {
                log(&lg, format!("Sensor: {e}"));
                fields.push(json!({
                    "name": "Sensor",
                    "value": truncate(e.to_string(), 1000),
                    "inline": false
                }));
            }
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
        match post(&cfg.webhook_url, embed) {
            Ok(_) => log(&lg, "Laporan terkirim."),
            Err(e) => log(&lg, format!("Gagal kirim laporan: {e}")),
        }

        let cooled = last_alert
            .map_or(true, |t| t.elapsed() >= Duration::from_secs(cfg.alert_cooldown_secs));
        if !alerts.is_empty() && cooled {
            let embed = json!({
                "title": format!("🚨 ALERT {host}"),
                "description": truncate(alerts.join("\n"), 4000),
                "color": 0xe74c3c
            });
            match post(&cfg.webhook_url, embed) {
                Ok(_) => {
                    last_alert = Some(Instant::now());
                    log(&lg, format!("Alert terkirim ({} sensor).", alerts.len()));
                }
                Err(e) => log(&lg, format!("Gagal kirim alert: {e}")),
            }
        }

        for _ in 0..cfg.interval_secs.max(5) {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            sleep(Duration::from_secs(1));
        }
    }
    log(&lg, "Monitoring dihentikan.");
}
