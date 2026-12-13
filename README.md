# PC Discord Monitor

Aplikasi Windows dengan jendela pengaturan. Mengirim suhu, daya (watt), CPU/RAM/disk/uptime ke Discord webhook secara berkala, plus alert jika melewati ambang.

## Cara pakai
1. Jalankan **LibreHardwareMonitor** sebagai Administrator, lalu *Options -> Remote Web Server -> Run*.
2. Jalankan `pc-discord-monitor.exe`.
3. Tempel Webhook URL, atur ambang alert, klik **Tes kirim**, lalu **Mulai monitoring**.
4. Pengaturan tersimpan otomatis di `config.toml` di sebelah exe.

## Build
- Lokal: `cargo build --release`
- GitHub: push folder ini, ambil exe dari tab Actions -> artifact.

## Autostart
Centang "Mulai monitoring otomatis saat dibuka", lalu daftarkan exe di Task Scheduler (trigger "At log on", Run with highest privileges).
