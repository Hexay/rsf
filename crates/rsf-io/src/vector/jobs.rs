//! The ports that ask the engine ([`Env`]), answered from the vector — the sun from its statics,
//! `BaseEntity.IsVisible` and `HBHFSensor.CountDetectedPlayers` from its recorded callees in order.

use rsf_vectors::Vector;
use serde_json::Value;

use super::queued::vec3;
use super::fluid_env::FluidAnswers;
use crate::env::{Climate, Env, Splashable, Sun};
use crate::graph::Io;
use crate::kind::UNPORTED;
use crate::trace::ToVal;
use crate::{catcher, detector, pump, solar, sprinkler, wheel, windmill};

pub type Job = fn(&mut Io, &mut dyn Env, u64) -> Option<Value>;

pub fn get(f: &str) -> Option<Job> {
    Some(match f {
        "SolarPanel.SunUpdate" => |io, env, id| ToVal::to_val(&solar::sun_update(io, env, id)),
        "ElectricWaterWheel.PowerUpdate" => |io, env, id| ToVal::to_val(&wheel::power_update(io, env, id)),
        "ElectricWaterWheel.WaterUpdate" => |io, env, id| ToVal::to_val(&wheel::water_update(io, env, id)),
        "WaterCatcher.CollectWater" | "WaterTreatmentWaterCatcher.CollectWater" => |io, env, id| ToVal::to_val(&catcher::collect_water(io, env, id)),
        "ElectricWindmill.WindUpdate" => |io, env, id| ToVal::to_val(&windmill::wind_update(io, env, id)),
        "ElectricWindmill.AmIVisible" => |io, env, id| ToVal::to_val(&windmill::am_i_visible(io, env, id)),
        "HBHFSensor.UpdatePassthroughAmount" => |io, env, id| ToVal::to_val(&detector::update_passthrough_amount(io, env, id)),
        "HBHFSensor.OnObjects" => |io, env, id| ToVal::to_val(&detector::on_objects(io, env, id)),
        "HBHFSensor.OnEmpty" => |io, env, id| ToVal::to_val(&detector::on_empty(io, env, id)),
        "WaterPump.CreateWater" => |io, env, id| ToVal::to_val(&pump::create_water(io, env, id)),
        "Sprinkler.DoSplash" => |io, env, id| ToVal::to_val(&sprinkler::do_splash(io, env, id)),
        _ => return None,
    })
}

pub struct VectorEnv {
    sun: Option<Sun>,
    visible: std::vec::IntoIter<Option<bool>>,
    counts: std::vec::IntoIter<Option<i32>>,
    /// The wheel's resolved WaterWheelMountable: `(AnyMounted(), Reserved11)`.
    mountable: Option<(bool, bool)>,
    pub fluid: FluidAnswers,
}

impl VectorEnv {
    pub fn new(v: &Vector) -> Self {
        let s = &v.pre.s;
        let sun = match (s.get("TOD_Sky.Instance.IsNight").and_then(Value::as_bool), vec3(s, "TOD_Sky.Instance.SunDirection")) {
            (Some(night), Some(direction)) => Some(Sun { night, direction }),
            _ => None,
        };
        let rets = |f: &str| v.calls.iter().filter(|c| c.f == f).map(|c| c.ret.clone()).collect::<Vec<_>>();
        let mut visible: Vec<Option<bool>> = rets("BaseEntity.IsVisible").iter().map(|r| r.as_ref().and_then(Value::as_bool)).collect();
        // nested in AmIVisible (a direct callee): its two looks, both true or the first false
        for r in rets("ElectricWindmill.AmIVisible") {
            let seen = r.as_ref().and_then(Value::as_bool);
            visible.extend(if seen == Some(true) { vec![seen, seen] } else { vec![seen] });
        }
        let mut counts: Vec<Option<i32>> = rets("HBHFSensor.CountDetectedPlayers").iter().map(|r| r.as_ref().and_then(Value::as_i64).map(|x| x as i32)).collect();
        // nested in UpdatePassthroughAmount: the count is what the sensor holds after
        if counts.is_empty() && v.calls.iter().any(|c| c.f == "HBHFSensor.UpdatePassthroughAmount") {
            // post is a diff against pre
            let held = v.post.nodes.iter().chain(&v.pre.nodes).filter(|n| n.id == v.ent).find_map(|n| n.v.get("detectedPlayers")?.as_i64());
            counts.push(held.map(|x| x as i32));
        }
        let me = v.pre.nodes.iter().find(|n| n.id == v.ent).map(|n| &n.v);
        let mountable = me.and_then(|m| {
            let flags = m.get("waterWheelMountable.flags")?.as_i64()?;
            Some((m.get("waterWheelMountable._mounted").is_some_and(|x| !x.is_null()), flags & 0x8_0000 != 0))
        });
        Self { sun, visible: visible.into_iter(), counts: counts.into_iter(), mountable, fluid: FluidAnswers::new(v) }
    }
}

fn unported(what: &str) -> ! {
    std::panic::panic_any(format!("{UNPORTED}{what}"))
}

impl crate::host::Host for VectorEnv {}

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

    fn count_detected_players(&mut self, _id: u64) -> i32 {
        self.counts.next().flatten().unwrap_or_else(|| unported("HBHFSensor.CountDetectedPlayers not recorded"))
    }

    fn wheel_mountable(&mut self, _id: u64) -> Option<(bool, bool)> {
        self.mountable
    }

    fn climate(&mut self, what: Climate, _pos: [f32; 3]) -> f32 {
        self.fluid.climate(what)
    }

    fn is_outside(&mut self, _id: u64, _offset: [f32; 3], _size: f32, _distance: f32) -> bool {
        self.fluid.is_outside()
    }

    fn water_at(&mut self, _id: u64) -> Option<String> {
        self.fluid.water_at()
    }

    fn splash_candidates(&mut self, _id: u64, _eyes: [f32; 3], _up: [f32; 3], _players: bool) -> Vec<Splashable> {
        self.fluid.candidates.clone()
    }

    fn wants_splash(&mut self, _target: Splashable, _liquid: &str, _amount: i32) -> bool {
        self.fluid.wants_splash()
    }

    fn do_splash(&mut self, _target: Splashable, _liquid: &str, _amount: i32) -> i32 {
        self.fluid.do_splash()
    }
}
