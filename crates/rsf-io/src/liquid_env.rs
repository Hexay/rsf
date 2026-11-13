//! The engine calls the fluid ports make, traced under vanilla's names so the vectors' callees
//! line up (the answers are the host's [`Env`]).

use crate::env::{Climate, Env, Splashable};
use crate::graph::Io;
use crate::trace::{float, int, traced, vec3};

/// `BaseEntity.IsVisible(position)` (maxDistance = infinity) on `target`.
pub fn is_visible(io: &mut Io, env: &mut dyn Env, target: u64, pos: [f32; 3]) -> bool {
    traced(io, "BaseEntity.IsVisible", Some(target), || vec![("position", vec3(pos)), ("maxDistance", float(f32::INFINITY))], |_| {
        env.is_visible(target, pos, f32::INFINITY)
    })
}

pub fn wants_splash(io: &mut Io, env: &mut dyn Env, t: Splashable, liquid: &str, amount: i32) -> bool {
    traced(io, &format!("{}.WantsSplash", t.class), Some(t.id), || vec![("amount", int(amount))], |_| env.wants_splash(t, liquid, amount))
}

pub fn splash(io: &mut Io, env: &mut dyn Env, t: Splashable, liquid: &str, amount: i32) -> i32 {
    traced(io, &format!("{}.DoSplash", t.class), Some(t.id), || vec![("amount", int(amount))], |_| env.do_splash(t, liquid, amount))
}

pub fn climate(io: &mut Io, env: &mut dyn Env, what: Climate, pos: [f32; 3]) -> f32 {
    let f = match what {
        Climate::Fog => "Climate.GetFog",
        Climate::Rain => "Climate.GetRain",
        Climate::Snow => "Climate.GetSnow",
    };
    traced(io, f, None, || vec![("position", vec3(pos))], |_| env.climate(what, pos))
}

pub fn is_outside(io: &mut Io, env: &mut dyn Env, id: u64, offset: [f32; 3], size: f32, distance: f32) -> bool {
    let args = || vec![("testPositionOffset", vec3(offset)), ("testSize", float(size)), ("testDistance", float(distance))];
    traced(io, "WaterCatcher.TestIsOutside", None, args, |_| env.is_outside(id, offset, size, distance))
}
