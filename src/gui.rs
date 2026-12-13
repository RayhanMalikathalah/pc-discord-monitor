use crate::{
    config::{self, Config},
    monitor::{self, Logger},
    report,
};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

type Log = Arc<Mutex<Vec<String>>>;

const INVALID_WEBHOOK: &str = "Invalid webhook URL. It must start with https://discord.com/api/webhooks/";

fn push(log: &Log, start: Instant, msg: &str) {
    let s = start.elapsed().as_secs();
    let line = format!("[{:02}:{:02}:{:02}] {}", s / 3600, (s % 3600) / 60, s % 60, msg);
    if let Ok(mut g) = log.lock() {
        g.push(line);
        let n = g.len();
        if n > 300 {
            g.drain(0..n - 300);
        }
    }
}

fn logger(log: &Log, start: Instant) -> Logger {
    let log = log.clone();
    Arc::new(move |m: String| push(&log, start, &m))
}

struct App {
    path: PathBuf,
    cfg: Config,
    show_hook: bool,
    stop: Option<Arc<AtomicBool>>,
    log: Log,
    started: Instant,
}

impl App {
    fn new(path: PathBuf) -> Self {
        let cfg = config::load(&path).unwrap_or_default();
        let mut app = Self {
            path,
            cfg,
            show_hook: false,
            stop: None,
            log: Arc::new(Mutex::new(Vec::new())),
            started: Instant::now(),
        };
        app.note("Ready.");
        if app.cfg.auto_start && config::webhook_valid(&app.cfg.webhook_url) {
            app.start();
        }
        app
    }

    fn note(&self, msg: &str) {
        push(&self.log, self.started, msg);
    }

    fn save_config(&self) -> bool {
        match config::save(&self.path, &self.cfg) {
            Ok(_) => {
                self.note("Settings saved.");
                true
            }
            Err(e) => {
                self.note(&format!("Failed to save: {e}"));
                false
            }
        }
    }

    fn start(&mut self) {
        if !config::webhook_valid(&self.cfg.webhook_url) {
            self.note(INVALID_WEBHOOK);
            return;
        }
        self.save_config();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        let cfg = self.cfg.clone();
        let lg = logger(&self.log, self.started);
        thread::spawn(move || monitor::run(cfg, stop, lg));
    }

    fn stop_monitor(&mut self) {
        if let Some(s) = self.stop.take() {
            s.store(true, Ordering::Relaxed);
        }
    }

    fn test(&self) {
        if !config::webhook_valid(&self.cfg.webhook_url) {
            self.note(INVALID_WEBHOOK);
            return;
        }
        let cfg = self.cfg.clone();
        let log = self.log.clone();
        let start = self.started;
        thread::spawn(move || match report::send_test(&cfg) {
            Ok(_) => push(&log, start, "Test succeeded. Check your Discord channel."),
            Err(e) => push(&log, start, &format!("Test failed: {e}")),
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));
        let running = self.stop.is_some();
        let (mut do_save, mut do_test, mut do_start, mut do_stop) = (false, false, false, false);

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("PC Discord Monitor");
            ui.add_space(8.0);

            egui::Grid::new("settings")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Webhook URL");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.cfg.webhook_url)
                                .password(!self.show_hook)
                                .desired_width(300.0),
                        );
                        ui.checkbox(&mut self.show_hook, "Show");
                    });
                    ui.end_row();

                    ui.label("PC name");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg.pc_name)
                            .hint_text("empty = hostname")
                            .desired_width(300.0),
                    );
                    ui.end_row();

                    ui.label("Sensor source");
                    egui::ComboBox::from_id_source("source")
                        .selected_text(match self.cfg.source.as_str() {
                            "lhm" => "LibreHardwareMonitor",
                            "auto" => "Auto (Core Temp, then LHM)",
                            _ => "Core Temp",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.cfg.source, "coretemp".to_string(), "Core Temp");
                            ui.selectable_value(&mut self.cfg.source, "lhm".to_string(), "LibreHardwareMonitor");
                            ui.selectable_value(&mut self.cfg.source, "auto".to_string(), "Auto (Core Temp, then LHM)");
                        });
                    ui.end_row();

                    ui.label("LibreHardwareMonitor URL");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg.lhm_url).desired_width(300.0),
                    );
                    ui.end_row();

                    ui.label("Report interval");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.interval_secs)
                            .clamp_range(5..=86400)
                            .suffix(" s"),
                    );
                    ui.end_row();

                    ui.label("Alert temperature above");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.temp_alert_c)
                            .clamp_range(30.0..=120.0)
                            .suffix(" °C"),
                    );
                    ui.end_row();

                    ui.label("Alert power above");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.power_alert_w)
                            .clamp_range(1.0..=2000.0)
                            .suffix(" W"),
                    );
                    ui.end_row();

                    ui.label("Alert cooldown");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.alert_cooldown_secs)
                            .clamp_range(10..=86400)
                            .suffix(" s"),
                    );
                    ui.end_row();

                    ui.label("");
                    ui.checkbox(&mut self.cfg.auto_start, "Start monitoring automatically when opened");
                    ui.end_row();
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                do_save = ui.button("Save").clicked();
                do_test = ui.button("Send test").clicked();
                if running {
                    do_stop = ui.button("Stop monitoring").clicked();
                } else {
                    do_start = ui.button("Start monitoring").clicked();
                }
                ui.label(if running { "Status: running" } else { "Status: stopped" });
            });

            ui.add_space(10.0);
            ui.separator();
            ui.label("Log");
            let lines = self.log.lock().map(|g| g.clone()).unwrap_or_default();
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for l in &lines {
                        ui.monospace(l);
                    }
                });
        });

        if do_save {
            self.save_config();
        }
        if do_test {
            self.test();
        }
        if do_start {
            self.start();
        }
        if do_stop {
            self.stop_monitor();
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn FreeConsole() -> i32;
}

pub fn launch(path: &Path) {
    unsafe {
        FreeConsole();
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([600.0, 580.0])
            .with_min_inner_size([520.0, 460.0]),
        ..Default::default()
    };
    let path = path.to_path_buf();
    let _ = eframe::run_native(
        "PC Discord Monitor",
        options,
        Box::new(move |_cc| Box::new(App::new(path))),
    );
}
