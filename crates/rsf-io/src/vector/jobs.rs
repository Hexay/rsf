//! The work-queue jobs: ports that ask the engine ([`Env`]), answered from the vector — the sun
//! from its statics, `BaseEntity.IsVisible` from its recorded callees in order.

use rsf_vectors::Vector;
use serde_json::Value;

use super::queued::vec3;
use crate::env::{Env, Sun};
use crate::graph::Io;
use crate::kind::UNPORTED;
use crate::{catcher, solar, wheel};

pub type Job = fn(&mut Io, &mut dyn Env, u64);

pub fn get(f: &str) -> Option<Job> {
    Some(match f {
        "SolarPanel.SunUpdate" => solar::sun_update,
        "ElectricWaterWheel.PowerUpdate" => |io, _, id| wheel::power_update(io, id),
        "ElectricWaterWheel.WaterUpdate" => wheel::water_update,
        "WaterCatcher.CollectWater" => catcher::collect_water,
        _ => return None,
    })
}

pub struct VectorEnv {
    sun: Option<Sun>,
    visible: std::vec::IntoIter<Option<bool>>,
}

impl VectorEnv {
    pub fn new(v: &Vector) -> Self {
        let s = &v.pre.s;
        let sun = match (s.get("TOD_Sky.Instance.IsNight").and_then(Value::as_bool), vec3(s, "TOD_Sky.Instance.SunDirection")) {
            (Some(night), Some(direction)) => Some(Sun { night, direction }),
            _ => None,
        };
        let visible: Vec<Option<bool>> = v.calls.iter().filter(|c| c.f == "BaseEntity.IsVisible").map(|c| c.ret.as_ref().and_then(Value::as_bool)).collect();
        Self { sun, visible: visible.into_iter() }
    }
}

fn unported(what: &str) -> ! {
    std::panic::panic_any(format!("{UNPORTED}{what}"))
}

impl Env for VectorEnv {
    fn sun(&mut self) -> Option<Sun> {
        Some(self.sun.unwrap_or_else(|| unported("TOD_Sky not recorded")))
    }

    fn is_visible(&mut self, _id: u64, _position: [f32; 3], _max: f32) -> bool {
        self.visible.next().flatten().unwrap_or_else(|| unported("BaseEntity.IsVisible not recorded"))
    }

    fn ocean_noise_speed(&mut self, _id: u64) -> f32 {
        unported("Mathf.PerlinNoise")
    }
}
