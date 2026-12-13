#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Temp,
    Power,
}

pub struct Sensor {
    pub chip: String,
    pub kind: Kind,
    pub name: String,
    pub value: f64,
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::Sampler;

#[cfg(windows)]
mod coretemp;
#[cfg(windows)]
mod lhm;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::Sampler;

#[cfg(not(any(target_os = "linux", windows)))]
mod unsupported;
#[cfg(not(any(target_os = "linux", windows)))]
pub use unsupported::Sampler;
