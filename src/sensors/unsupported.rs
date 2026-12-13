use super::Sensor;
use crate::config::Config;

pub struct Sampler;

impl Sampler {
    pub fn new(_cfg: &Config) -> Self {
        Self
    }

    pub fn sample(&mut self) -> Result<(Vec<Sensor>, String), String> {
        Err("This platform is not supported.".into())
    }
}
