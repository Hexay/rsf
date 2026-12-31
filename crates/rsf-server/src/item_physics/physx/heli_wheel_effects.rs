//! `ScrapTransportHelicopterWheelEffects`, one on each wheel of a helicopter the scene simulates: the bump when it touches down.
//! TODO(exact): its order among a frame's `Update`s; whether an attack helicopter's wheels carry it.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_unity::arr;
use rsf_unity::unity::transform::{Local, world_position};

use super::Scene;
use super::cars::CarPx;
use crate::deployable::ctx;
use crate::entity::bounds::world_frame;

const MIN_TIME: f32 = 0.25;

/// `impactEffect` and `minDistBetweenEffects` per class, as vanilla's components hold them (data/repro/rides.probes.toml).
const EFFECTS: [(&str, &str, f32); 2] = [
    ("Minicopter", "assets/content/vehicles/minicopter/effects/minicopter-wheel-impact.prefab", 0.1),
    ("ScrapTransportHelicopter", "assets/content/vehicles/scrap heli carrier/effects/wheel-impact.prefab", 0.25),
];

/// One component's `wasGrounded`, `lastEffectPlayed` and `lastCollisionPos`.
#[derive(Debug, Clone, Copy)]
pub struct WheelTouch {
    was_grounded: bool,
    last_played: f32,
    last_at: Vec3,
}

impl Default for WheelTouch {
    fn default() -> Self {
        Self { was_grounded: false, last_played: 0.0, last_at: v3(0.0, 0.0, 0.0) }
    }
}

impl WheelTouch {
    /// Whether this frame's touchdown at `at` plays the effect.
    fn update(&mut self, grounded: bool, at: Vec3, now: f32, min_distance: f32) -> bool {
        let landed = grounded && !self.was_grounded;
        self.was_grounded = grounded;
        let near = arr::magnitude(arr::sub(arr::arr(at), arr::arr(self.last_at))) < min_distance && self.last_played != 0.0;
        if !landed || now < self.last_played + MIN_TIME || near {
            return false;
        }
        (self.last_played, self.last_at) = (now, at);
        true
    }
}

fn touchdowns(c: &mut CarPx, root: Local, now: f32, min_distance: f32) -> Vec<Vec3> {
    c.touches.resize(c.rigs.len(), WheelTouch::default());
    let mut played = Vec::new();
    for (i, touch) in c.touches.iter_mut().enumerate() {
        let chain: Vec<Local> = std::iter::once(root).chain(c.rigs[i].levels.iter().copied()).collect();
        let at = world_position(&chain);
        if touch.update(c.enabled[i] && c.hits[i].in_air == 0, at, now, min_distance) {
            played.push(at);
        }
    }
    played
}

/// port: ScrapTransportHelicopterWheelEffects.Update — with `DoImpactEffect`; once a frame, after its fixed steps, at `Time.time` = `now`.
/// A replay's effects are its pins' (`vehicle_collisions`).
#[crate::probe::hit]
pub fn update(world: &mut World, now: f32) {
    let pinned = crate::populate::pinned::active(world);
    let cars: Vec<Entity> = world.get_non_send::<Scene>().map(|s| s.cars.iter().map(|c| c.e).collect()).unwrap_or_default();
    for e in cars {
        let Some(&(_, path, min_distance)) = EFFECTS.iter().find(|(class, ..)| ctx::is(world, e, class)) else { continue };
        let (position, rotation) = world_frame(world, e);
        let root = Local { position, rotation, scale: v3(1.0, 1.0, 1.0) };
        let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
        let Some(c) = s.cars.iter_mut().find(|c| c.e == e) else { continue };
        let played = touchdowns(c, root, now, min_distance);
        if pinned {
            continue;
        }
        let up = rotation.rotate(v3(0.0, 1.0, 0.0));
        for at in played {
            crate::combat::effects::run_at(world, path, at, up, 0);
        }
    }
}
