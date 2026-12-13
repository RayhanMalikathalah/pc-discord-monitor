use crate::{config::Config, report, sensors::{Kind, Sampler}};
use serde_json::json;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::sleep,
    time::{Duration, Instant},
};
use sysinfo::System;

pub type Logger = Arc<dyn Fn(String) + Send + Sync>;

pub fn run(cfg: Config, stop: Arc<AtomicBool>, log: Logger) {
    let mut sys = System::new_all();
    let mut sampler = Sampler::new(&cfg);
    sleep(Duration::from_millis(1500));

    let host = report::host_name(&cfg);
    log(format!("Monitoring '{host}' every {} seconds.", cfg.interval_secs));

    let mut last_alert: Option<Instant> = None;
    let mut noted = false;

    while !stop.load(Ordering::Relaxed) {
        sys.refresh_all();
        let sensors = sampler.sample();
        match &sensors {
            Ok((list, note)) => {
                if !noted {
                    let t = list.iter().filter(|s| s.kind == Kind::Temp).count();
                    let w = list.iter().filter(|s| s.kind == Kind::Power).count();
                    log(format!("{note} | temperature sensors: {t}, power sensors: {w}"));
                    noted = true;
                }
            }
            Err(e) => log(format!("Sensors: {e}")),
        }

        let (embed, alerts) = report::build(&cfg, &host, &sys, &sensors);
        match report::post(&cfg.webhook_url, embed) {
            Ok(_) => log("Report sent.".into()),
            Err(e) => log(format!("Failed to send report: {e}")),
        }

        let cooled = last_alert
            .map_or(true, |t| t.elapsed() >= Duration::from_secs(cfg.alert_cooldown_secs));
        if !alerts.is_empty() && cooled {
            let embed = json!({
                "title": format!("🚨 ALERT {host}"),
                "description": alerts.join("\n").chars().take(4000).collect::<String>(),
                "color": 0xe74c3c
            });
            match report::post(&cfg.webhook_url, embed) {
                Ok(_) => {
                    last_alert = Some(Instant::now());
                    log(format!("Alert sent ({} sensors).", alerts.len()));
                }
                Err(e) => log(format!("Failed to send alert: {e}")),
            }
        }

        for _ in 0..cfg.interval_secs.max(5) {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            sleep(Duration::from_secs(1));
        }
    }
    log("Monitoring stopped.".into());
}
