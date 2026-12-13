mod config;
#[cfg(windows)]
mod gui;
mod monitor;
mod report;
mod sensors;

use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::exit,
    sync::{atomic::AtomicBool, Arc},
    thread::sleep,
    time::Duration,
};

const HELP: &str = "PC Discord Monitor

Usage:
  pc-discord-monitor [--config FILE] <command>

Commands:
  setup     enter the webhook and settings interactively
  run       start monitoring (default on Linux)
  test      send a test message to Discord
  sensors   print the temperature and power sensors that can be read
  help      show this help

On Windows, running without a command opens the window.
Without --config, config.toml next to the executable is used.";

fn ask(prompt: &str, default: &str) -> String {
    if default.is_empty() {
        print!("{prompt}: ");
    } else {
        print!("{prompt} [{default}]: ");
    }
    let _ = io::stdout().flush();
    let mut s = String::new();
    if io::stdin().read_line(&mut s).unwrap_or(0) == 0 {
        eprintln!("\nInput closed.");
        exit(1);
    }
    let s = s.trim().to_string();
    if s.is_empty() {
        default.to_string()
    } else {
        s
    }
}

fn load_or_exit(path: &Path) -> config::Config {
    let cfg = match config::load(path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            eprintln!("Run first: pc-discord-monitor --config {} setup", path.display());
            exit(1);
        }
    };
    if !config::webhook_valid(&cfg.webhook_url) {
        eprintln!("webhook_url in {} is not valid. Run 'setup'.", path.display());
        exit(1);
    }
    cfg
}

fn setup(path: &Path) {
    let mut cfg = config::load(path).unwrap_or_default();
    loop {
        let url = ask("Discord webhook URL", &cfg.webhook_url);
        if config::webhook_valid(&url) {
            cfg.webhook_url = url.trim().to_string();
            break;
        }
        println!("Invalid URL. It must start with https://discord.com/api/webhooks/");
    }
    cfg.pc_name = ask("PC name (empty = hostname)", &cfg.pc_name);
    cfg.interval_secs = ask("Report interval (seconds)", &cfg.interval_secs.to_string())
        .parse()
        .unwrap_or(cfg.interval_secs);
    cfg.temp_alert_c = ask("Alert when temperature is above (C)", &cfg.temp_alert_c.to_string())
        .parse()
        .unwrap_or(cfg.temp_alert_c);
    cfg.power_alert_w = ask("Alert when power is above (W)", &cfg.power_alert_w.to_string())
        .parse()
        .unwrap_or(cfg.power_alert_w);
    cfg.alert_cooldown_secs = ask("Alert cooldown (seconds)", &cfg.alert_cooldown_secs.to_string())
        .parse()
        .unwrap_or(cfg.alert_cooldown_secs);

    match config::save(path, &cfg) {
        Ok(_) => println!("Saved to {}", path.display()),
        Err(e) => {
            eprintln!("Failed to save: {e}");
            exit(1);
        }
    }
    if ask("Send a test message now? (y/n)", "y").to_lowercase().starts_with('y') {
        run_test(&cfg);
    }
}

fn run_test(cfg: &config::Config) {
    match report::send_test(cfg) {
        Ok(_) => println!("Test succeeded. Check your Discord channel."),
        Err(e) => {
            eprintln!("Test failed: {e}");
            exit(1);
        }
    }
}

fn show_sensors(path: &Path) {
    let cfg = config::load(path).unwrap_or_default();
    let mut sampler = sensors::Sampler::new(&cfg);
    sleep(Duration::from_millis(1500));
    match sampler.sample() {
        Ok((list, note)) => {
            if list.is_empty() {
                println!("No temperature or power sensors found.");
            }
            for s in &list {
                let unit = if s.kind == sensors::Kind::Temp { "C" } else { "W" };
                println!("[{}] {}: {:.1} {}", s.chip, s.name, s.value, unit);
            }
            println!("{note}");
        }
        Err(e) => println!("{e}"),
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut cfg_path: PathBuf = config::default_path();
    if let Some(i) = args.iter().position(|a| a == "--config") {
        if i + 1 >= args.len() {
            eprintln!("--config requires a file path.");
            exit(2);
        }
        cfg_path = PathBuf::from(args[i + 1].clone());
        args.drain(i..i + 2);
    }

    #[cfg(windows)]
    {
        if args.is_empty() {
            gui::launch(&cfg_path);
            return;
        }
    }

    match args.first().map(String::as_str).unwrap_or("run") {
        "setup" => setup(&cfg_path),
        "test" => run_test(&load_or_exit(&cfg_path)),
        "sensors" => show_sensors(&cfg_path),
        "run" => monitor::run(
            load_or_exit(&cfg_path),
            Arc::new(AtomicBool::new(false)),
            Arc::new(|m: String| println!("{m}")),
        ),
        "help" | "-h" | "--help" => println!("{HELP}"),
        other => {
            eprintln!("Unknown command: {other}\n\n{HELP}");
            exit(2);
        }
    }
}
