use super::{Kind, Sensor};
use std::ffi::c_void;

#[link(name = "kernel32")]
extern "system" {
    fn OpenFileMappingA(access: u32, inherit: i32, name: *const u8) -> *mut c_void;
    fn MapViewOfFile(h: *mut c_void, access: u32, hi: u32, lo: u32, bytes: usize) -> *mut c_void;
    fn UnmapViewOfFile(p: *const c_void) -> i32;
    fn CloseHandle(h: *mut c_void) -> i32;
}

const FILE_MAP_READ: u32 = 0x0004;
const OFF_TJMAX: usize = 1024;
const OFF_CORE_CNT: usize = 1536;
const OFF_CPU_CNT: usize = 1540;
const OFF_TEMP: usize = 1544;
const OFF_NAME: usize = 2584;
const OFF_FAHRENHEIT: usize = 2684;
const OFF_DELTA: usize = 2685;
const OFF_POWER_OK: usize = 2687;
const OFF_VERSION: usize = 2688;
const OFF_POWER: usize = 3204;

pub fn read() -> Result<(Vec<Sensor>, String), String> {
    unsafe {
        let mut handle = OpenFileMappingA(FILE_MAP_READ, 0, b"CoreTempMappingObjectEx\0".as_ptr());
        if handle.is_null() {
            handle = OpenFileMappingA(
                FILE_MAP_READ,
                0,
                b"Global\\CoreTempMappingObjectEx\0".as_ptr(),
            );
        }
        if handle.is_null() {
            return Err("Core Temp not detected. Make sure Core Temp is running.".into());
        }
        let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0);
        if view.is_null() {
            CloseHandle(handle);
            return Err("Failed to open Core Temp shared memory.".into());
        }

        let base = view as *const u8;
        let u32_at = |o: usize| std::ptr::read_unaligned(base.add(o) as *const u32);
        let f32_at = |o: usize| std::ptr::read_unaligned(base.add(o) as *const f32);
        let u8_at = |o: usize| *base.add(o);

        let core_cnt = u32_at(OFF_CORE_CNT) as usize;
        let cpu_cnt = u32_at(OFF_CPU_CNT) as usize;
        let version = u32_at(OFF_VERSION);

        let result = if core_cnt == 0 || cpu_cnt == 0 || cpu_cnt > 128 || core_cnt * cpu_cnt > 256 {
            Err(format!(
                "Invalid Core Temp data (cpu={cpu_cnt}, core={core_cnt}, version={version})."
            ))
        } else {
            let fahrenheit = u8_at(OFF_FAHRENHEIT) != 0;
            let delta = u8_at(OFF_DELTA) != 0;
            let power_ok = u8_at(OFF_POWER_OK) != 0;

            let mut name_bytes = Vec::new();
            for i in 0..100 {
                let b = u8_at(OFF_NAME + i);
                if b == 0 {
                    break;
                }
                name_bytes.push(b);
            }
            let mut cpu_name = String::from_utf8_lossy(&name_bytes).trim().to_string();
            if cpu_name.is_empty() {
                cpu_name = "CPU".into();
            }

            let mut out = Vec::new();
            for cpu in 0..cpu_cnt {
                let tjmax = u32_at(OFF_TJMAX + cpu * 4) as f64;
                for core in 0..core_cnt {
                    let idx = cpu * core_cnt + core;
                    let mut t = f32_at(OFF_TEMP + idx * 4) as f64;
                    if delta {
                        t = tjmax - t;
                    }
                    if fahrenheit {
                        t = (t - 32.0) / 1.8;
                    }
                    let name = if cpu_cnt > 1 {
                        format!("CPU{} Core #{}", cpu + 1, core + 1)
                    } else {
                        format!("Core #{}", core + 1)
                    };
                    out.push(Sensor {
                        chip: cpu_name.clone(),
                        kind: Kind::Temp,
                        name,
                        value: t,
                    });
                }
                if power_ok {
                    out.push(Sensor {
                        chip: cpu_name.clone(),
                        kind: Kind::Power,
                        name: if cpu_cnt > 1 {
                            format!("CPU{} Package", cpu + 1)
                        } else {
                            "CPU Package".into()
                        },
                        value: f32_at(OFF_POWER + cpu * 4) as f64,
                    });
                }
            }
            let note = format!(
                "Core Temp: {cpu_cnt} CPU, {core_cnt} cores, struct v{version}, power {}",
                if power_ok { "supported" } else { "not reported by CPU" }
            );
            Ok((out, note))
        };

        UnmapViewOfFile(view);
        CloseHandle(handle);
        result
    }
}
