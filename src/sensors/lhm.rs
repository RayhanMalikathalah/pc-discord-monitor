use super::{Kind, Sensor};
use serde_json::Value;
use std::time::Duration;

const CATEGORIES: [&str; 5] = ["Temperatures", "Powers", "Load", "Fans", "Clocks"];

fn parse_num(s: &str) -> f64 {
    s.split_whitespace()
        .next()
        .unwrap_or("")
        .replace(',', ".")
        .parse()
        .unwrap_or(f64::NAN)
}

fn walk(node: &Value, hw: &str, cat: &str, out: &mut Vec<Sensor>) {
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
        let kind = match cat {
            "Temperatures" => Some(Kind::Temp),
            "Powers" => Some(Kind::Power),
            _ => None,
        };
        let value = parse_num(node["Value"].as_str().unwrap_or(""));
        if let (Some(kind), false) = (kind, value.is_nan()) {
            out.push(Sensor {
                chip: hw.to_string(),
                kind,
                name: text.to_string(),
                value,
            });
        }
    }
    if let Some(ch) = children {
        for c in ch {
            walk(c, &hw_now, &cat_now, out);
        }
    }
}

pub fn read(url: &str) -> Result<(Vec<Sensor>, String), String> {
    let tree: Value = ureq::get(url)
        .timeout(Duration::from_secs(5))
        .call()
        .map_err(|e| format!("LibreHardwareMonitor unreachable: {e}"))?
        .into_json()
        .map_err(|e| format!("LibreHardwareMonitor returned invalid data: {e}"))?;
    let mut out = Vec::new();
    walk(&tree, "", "", &mut out);
    Ok((out, "LibreHardwareMonitor".into()))
}
