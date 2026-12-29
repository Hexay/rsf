//! `+rsf.pushshadow 1`: in a replay, [`super::push_trigger`] runs beside the recording's pushes ([`super::pins`]) and
//! sends nothing. Both sides are logged (`server.log`, grep `push_shadow`), one line per push, zero and enter.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use crate::config::ServerConfig;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::entity::bounds::{parent_entity, position};
use crate::entity::player::Player;

pub(super) fn on(world: &World) -> bool {
    world.get_resource::<ServerConfig>().is_some_and(|c| c.push_shadow)
}

/// The recording's push of `player`, sent by vanilla at `at` (the pins' clock); its parent is vanilla's net id.
pub(super) fn recorded(world: &World, player: NetId, at: f64, args: &[u8]) {
    let Some(&e) = world.resource::<NetIndex>().0.get(&player).filter(|_| on(world)) else { return };
    let f = |i: usize| args.get(i..i + 4).and_then(|b| b.try_into().ok()).map_or(0.0, f32::from_le_bytes);
    let parent = args.get(12..20).and_then(|b| b.try_into().ok()).map_or(0, u64::from_le_bytes);
    line(world, &format!("vanilla {at:.4}"), e, rsf_physics::v3(f(0), f(4), f(8)), parent);
}

/// `step`: the pins' clock at the last physics step's fixed time; `t`: at this frame.
pub(super) fn line(world: &World, side: &str, player: Entity, velocity: Vec3, parent: u64) {
    if !on(world) {
        return;
    }
    let t = crate::populate::pinned::clock(world).unwrap_or_default();
    let step = super::hurt::step_clock(world).unwrap_or_default();
    let user = world.get::<Player>(player).map_or(0, |p| p.userid);
    let at = position(world, player).unwrap_or(Vec3::ZERO);
    let on = parent_entity(world, player).and_then(|p| Some((world.get::<Networkable>(p)?.id.0, position(world, p)?)));
    let (now_on, boat) = on.unwrap_or((0, Vec3::ZERO));
    tracing::info!(
        "{side} t {t:.4} step {step:.4} user {user} v {:.4} {:.4} {:.4} parent {parent} at {:.3} {:.3} {:.3} on {now_on} {:.3} {:.3} {:.3} flags {:#x}",
        velocity.x, velocity.y, velocity.z, at.x, at.y, at.z, boat.x, boat.y, boat.z,
        crate::entity::standing::model_flags_of(world, player)
    );
}
