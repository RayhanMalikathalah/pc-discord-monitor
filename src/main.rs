#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod coretemp;
mod monitor;

use config::Config;
use eframe::egui;
use monitor::Log;
use std::{
    sync::{atomic::AtomicBool, atomic::Ordering, Arc, Mutex},
    thread,
    time::Duration,
};

struct App {
    cfg: Config,
    show_hook: bool,
    stop: Option<Arc<AtomicBool>>,
    log: Log,
}

impl App {
    fn new() -> Self {
        let cfg = config::load();
        let mut app = Self {
            cfg,
            show_hook: false,
            stop: None,
            log: Arc::new(Mutex::new(Vec::new())),
        };
        monitor::log(&app.log, "Aplikasi siap.");
        if app.cfg.auto_start && config::webhook_valid(&app.cfg.webhook_url) {
            app.start();
        }
        app
    }

    fn save_config(&self) -> bool {
        match config::save(&self.cfg) {
            Ok(_) => {
                monitor::log(&self.log, "Pengaturan disimpan.");
                true
            }
            Err(e) => {
                monitor::log(&self.log, format!("Gagal menyimpan: {e}"));
                false
            }
        }
    }

    fn start(&mut self) {
        if !config::webhook_valid(&self.cfg.webhook_url) {
            monitor::log(
                &self.log,
                "Webhook URL tidak valid. Harus diawali https://discord.com/api/webhooks/",
            );
            return;
        }
        self.save_config();
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(stop.clone());
        let (cfg, lg) = (self.cfg.clone(), self.log.clone());
        thread::spawn(move || monitor::run(cfg, stop, lg));
    }

    fn stop(&mut self) {
        if let Some(s) = self.stop.take() {
            s.store(true, Ordering::Relaxed);
        }
    }

    fn test(&self) {
        if !config::webhook_valid(&self.cfg.webhook_url) {
            monitor::log(
                &self.log,
                "Webhook URL tidak valid. Harus diawali https://discord.com/api/webhooks/",
            );
            return;
        }
        let (cfg, lg) = (self.cfg.clone(), self.log.clone());
        thread::spawn(move || match monitor::send_test(&cfg) {
            Ok(_) => monitor::log(&lg, "Tes berhasil, cek channel Discord Anda."),
            Err(e) => monitor::log(&lg, format!("Tes gagal: {e}")),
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
                        ui.checkbox(&mut self.show_hook, "Tampilkan");
                    });
                    ui.end_row();

                    ui.label("Nama PC");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg.pc_name)
                            .hint_text("kosong = hostname")
                            .desired_width(300.0),
                    );
                    ui.end_row();

                    ui.label("Sumber sensor");
                    egui::ComboBox::from_id_source("source")
                        .selected_text(match self.cfg.source.as_str() {
                            "lhm" => "LibreHardwareMonitor",
                            "auto" => "Otomatis (Core Temp, lalu LHM)",
                            _ => "Core Temp",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.cfg.source, "coretemp".to_string(), "Core Temp");
                            ui.selectable_value(&mut self.cfg.source, "lhm".to_string(), "LibreHardwareMonitor");
                            ui.selectable_value(&mut self.cfg.source, "auto".to_string(), "Otomatis (Core Temp, lalu LHM)");
                        });
                    ui.end_row();

                    ui.label("URL LibreHardwareMonitor");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg.lhm_url).desired_width(300.0),
                    );
                    ui.end_row();

                    ui.label("Interval laporan");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.interval_secs)
                            .clamp_range(5..=86400)
                            .suffix(" detik"),
                    );
                    ui.end_row();

                    ui.label("Alert suhu di atas");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.temp_alert_c)
                            .clamp_range(30.0..=120.0)
                            .suffix(" °C"),
                    );
                    ui.end_row();

                    ui.label("Alert daya di atas");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.power_alert_w)
                            .clamp_range(1.0..=2000.0)
                            .suffix(" W"),
                    );
                    ui.end_row();

                    ui.label("Jeda antar alert");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.alert_cooldown_secs)
                            .clamp_range(10..=86400)
                            .suffix(" detik"),
                    );
                    ui.end_row();

                    ui.label("");
                    ui.checkbox(&mut self.cfg.auto_start, "Mulai monitoring otomatis saat dibuka");
                    ui.end_row();
                });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                do_save = ui.button("Simpan").clicked();
                do_test = ui.button("Tes kirim").clicked();
                if running {
                    do_stop = ui.button("Hentikan monitoring").clicked();
                } else {
                    do_start = ui.button("Mulai monitoring").clicked();
                }
                ui.label(if running { "Status: berjalan" } else { "Status: berhenti" });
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
            self.stop();
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([600.0, 560.0])
            .with_min_inner_size([520.0, 440.0]),
        ..Default::default()
    };
    eframe::run_native(
        "PC Discord Monitor",
        options,
        Box::new(|_cc| Box::new(App::new())),
    )
}
