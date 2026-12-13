use super::{Kind, Sensor};
use crate::config::Config;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

fn sys(path: &str) -> PathBuf {
    let root = std::env::var("PCM_SYSFS").unwrap_or_else(|_| "/sys".to_string());
    PathBuf::from(root).join(path)
}

fn read_trim(p: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

fn read_num(p: impl AsRef<Path>) -> Option<f64> {
    read_trim(p)?.parse().ok()
}

fn hwmon_dirs() -> Vec<PathBuf> {
    let mut v = fs::read_dir(sys("class/hwmon"))
        .map(|rd| rd.flatten().map(|e| e.path()).collect::<Vec<_>>())
        .unwrap_or_default();
    v.sort();
    v
}

fn scan_hwmon(chips: &[&str]) -> Vec<Sensor> {
    let mut out = Vec::new();
    for d in hwmon_dirs() {
        let chip = match read_trim(d.join("name")) {
            Some(c) => c,
            None => continue,
        };
        if !chips.contains(&chip.as_str()) {
            continue;
        }
        for i in 1..=64 {
            if let Some(v) = read_num(d.join(format!("temp{i}_input"))) {
                let name = read_trim(d.join(format!("temp{i}_label")))
                    .unwrap_or_else(|| format!("temp{i}"));
                out.push(Sensor {
                    chip: chip.clone(),
                    kind: Kind::Temp,
                    name,
                    value: v / 1000.0,
                });
            }
        }
        for i in 1..=4 {
            if let Some(v) = read_num(d.join(format!("power{i}_input"))) {
                let name = read_trim(d.join(format!("power{i}_label")))
                    .unwrap_or_else(|| format!("power{i}"));
                out.push(Sensor {
                    chip: chip.clone(),
                    kind: Kind::Power,
                    name,
                    value: v / 1_000_000.0,
                });
            }
        }
    }
    out
}

fn scan_thermal_zones() -> Vec<Sensor> {
    let mut out = Vec::new();
    for i in 0..32 {
        let base = sys(&format!("class/thermal/thermal_zone{i}"));
        if let Some(v) = read_num(base.join("temp")) {
            let name = read_trim(base.join("type")).unwrap_or_else(|| format!("zone{i}"));
            out.push(Sensor {
                chip: "thermal".into(),
                kind: Kind::Temp,
                name,
                value: v / 1000.0,
            });
        }
    }
    out
}

fn read_temps() -> Vec<Sensor> {
    let mut s = scan_hwmon(&["coretemp", "k10temp", "zenpower"]);
    if s.is_empty() {
        s = scan_hwmon(&["cpu_thermal", "cpu-thermal", "soc_thermal", "acpitz"]);
    }
    if s.is_empty() {
        s = scan_thermal_zones();
    }
    s
}

struct Zone {
    name: String,
    energy: PathBuf,
    max: f64,
    last: Option<f64>,
}

struct Rapl {
    zones: Vec<Zone>,
    last_time: Option<Instant>,
    denied: bool,
}

impl Rapl {
    fn new() -> Self {
        let mut zones = Vec::new();
        let mut denied = false;
        if let Ok(rd) = fs::read_dir(sys("class/powercap")) {
            let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            dirs.sort();
            for d in dirs {
                let fname = d
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();
                if !fname.starts_with("intel-rapl:") || fname.matches(':').count() != 1 {
                    continue;
                }
                let energy = d.join("energy_uj");
                if !energy.exists() {
                    continue;
                }
                if fs::read_to_string(&energy).is_err() {
                    denied = true;
                }
                let raw = read_trim(d.join("name")).unwrap_or_else(|| fname.clone());
                let name = if let Some(n) = raw.strip_prefix("package-") {
                    format!("CPU Package {n}")
                } else if raw == "psys" {
                    "Platform (psys)".to_string()
                } else {
                    raw
                };
                let max = read_num(d.join("max_energy_range_uj")).unwrap_or(0.0);
                zones.push(Zone {
                    name,
                    energy,
                    max,
                    last: None,
                });
            }
        }
        Self {
            zones,
            last_time: None,
            denied,
        }
    }

    fn read(&mut self) -> Vec<Sensor> {
        let now = Instant::now();
        let dt = self.last_time.map(|t| now.duration_since(t).as_secs_f64());
        let mut out = Vec::new();
        for z in &mut self.zones {
            let cur = match read_num(&z.energy) {
                Some(v) => v,
                None => continue,
            };
            if let (Some(prev), Some(dt)) = (z.last, dt) {
                if dt > 0.0 {
                    let delta = if cur >= prev {
                        cur - prev
                    } else {
                        cur + z.max - prev
                    };
                    out.push(Sensor {
                        chip: "rapl".into(),
                        kind: Kind::Power,
                        name: z.name.clone(),
                        value: delta / 1e6 / dt,
                    });
                }
            }
            z.last = Some(cur);
        }
        self.last_time = Some(now);
        out
    }

    fn status(&self) -> String {
        if self.zones.is_empty() {
            "Power: RAPL unavailable (CPU or kernel does not support it).".into()
        } else if self.denied {
            "Power: RAPL found but access denied. Run as root (sudo).".into()
        } else {
            format!("Power: RAPL active ({} zones).", self.zones.len())
        }
    }
}

pub struct Sampler {
    rapl: Rapl,
}

impl Sampler {
    pub fn new(_cfg: &Config) -> Self {
        let mut rapl = Rapl::new();
        rapl.read();
        Self { rapl }
    }

    pub fn sample(&mut self) -> Result<(Vec<Sensor>, String), String> {
        let mut list = read_temps();
        list.extend(self.rapl.read());
        Ok((list, self.rapl.status()))
    }
}
