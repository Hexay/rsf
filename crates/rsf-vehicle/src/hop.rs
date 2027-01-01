//! The pedal bikes' hop (`Bike.hasBunnyhop`).

use crate::Vehicle;
use crate::bike_port::performance_fraction;
use crate::env::{Env, get_speed, is_waterlogged};
use crate::flags::RESERVED10;
use crate::math::clamp01;
use crate::ride::{grounded, set_flag};

/// `hasBunnyhop`, `timeSinceLastBunnyhop`'s zero time.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hop {
    pub has: bool,
    pub last: f32,
}

fn since(env: &mut dyn Env, v: &Vehicle) -> f32 {
    env.time() - v.ride.hop.last
}

/// port: Bike.CanBunnyHop
pub fn can_bunny_hop(env: &mut dyn Env, v: &Vehicle) -> bool {
    since(env, v) > 3.0 && grounded(env, v) && !is_waterlogged(env, v) && f64::from(v.ride.sprint_left) >= 0.1
}

/// port: Bike.DoBunnyHop
pub fn do_bunny_hop(env: &mut dyn Env, v: &mut Vehicle) {
    set_flag(env, v, RESERVED10, true);
    let wide = f64::from;
    let speed = get_speed(env, "GroundVehicle.GetSpeed", v.id);
    let share = ((wide(speed) * wide(0.3f32)) as f32).abs();
    let performance = performance_fraction(env.health_fraction(v.id));
    let extra = ((wide(share) * wide(v.ride.sprint_left) * wide(performance)) as f32).min(10.0);
    env.push_up(v.id, (2.5 + wide(extra)) as f32);
    v.ride.sprint_left = clamp01((wide(v.ride.sprint_left) - wide(0.1f32)) as f32);
    v.ride.hop.last = env.time();
}

/// The end of `Bike.VehicleFixedUpdate`: on the ground again.
pub fn end_bunny_hop(env: &mut dyn Env, v: &mut Vehicle) {
    if v.ride.hop.has && v.flags & RESERVED10 != 0 && grounded(env, v) && since(env, v) >= 0.5 {
        set_flag(env, v, RESERVED10, false);
    }
}
