use super::{coretemp, lhm, Sensor};
use crate::config::Config;

pub struct Sampler {
    source: String,
    lhm_url: String,
}

impl Sampler {
    pub fn new(cfg: &Config) -> Self {
        Self {
            source: cfg.source.clone(),
            lhm_url: cfg.lhm_url.clone(),
        }
    }

    pub fn sample(&mut self) -> Result<(Vec<Sensor>, String), String> {
        match self.source.as_str() {
            "lhm" => lhm::read(&self.lhm_url),
            "auto" => coretemp::read()
                .or_else(|e1| lhm::read(&self.lhm_url).map_err(|e2| format!("{e1} | {e2}"))),
            _ => coretemp::read(),
        }
    }
}
