//! `SupplySignal` (a `TimedExplosive`): its fuse calls a cargo plane to within 20 m of it, then
//! it smokes (On) for 210 s.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::Timer;
use crate::base::flags::ON;
use crate::entity::Transform;
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep;
use crate::math::Vec3;

/// `Invoke(FinishUp, 210f)`.
const SMOKE_FOR: f32 = 210.0;

pub fn is_supply_signal(world: &World, e: Entity) -> bool {
    super::is(world, e, "SupplySignal")
}

/// port: SupplySignal.Explode — `EntityToCreate` (created at the origin) gets
/// `InitDropPosition(position ± 20 m)` before `Spawn`; no blast.
#[crate::probe::hit]
pub fn explode(world: &mut World, e: Entity) {
    if let Some(path) = super::raw_field(world, e, "EntityToCreate").and_then(|v| v.as_str().map(str::to_owned)) {
        let (ox, oz) = crate::rand::range2(world, "SupplySignal.Explode", (-20.0, 20.0), (-20.0, 20.0));
        let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
        let drop = v3(pos.x + ox, pos.y, pos.z + oz);
        let plane = super::spawn_with(world, &path, Vec3::new(0.0, 0.0, 0.0), |world, plane| {
            super::cargo_plane::init_drop_position(world, plane, drop);
        });
        if let Some(plane) = plane {
            crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnCargoPlaneSignaled, plane, e);
        }
    }
    invoke_lockstep::invoke(world, e, Invoke::Event(Timer::SignalFinishUp), SMOKE_FOR);
    crate::weapons::explosive::set_flag_local(world, e, ON, true);
    crate::entity::network::send_network_update_immediate(world, e);
}
