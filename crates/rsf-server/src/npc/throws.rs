//! Grenades the recording's NPCs threw (rsf.pins `npc_throws`): their AI chose the throw and the
//! target, so the deployed grenade appears where vanilla's did, with vanilla's uid, and flies its
//! track (`animal::puppet` steps); its fuse, explosion and damage are ours (`weapons::explosive`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::pins::ThrowPin;
use crate::entity::groups::switch_group;
use crate::entity::{NetId, NetIds, NetIndex, network, spawn};
use crate::math::Vec3;
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::weapons::explosive::{self, Explosive};
use crate::weapons::flight::Body;

/// port: ThrownWeapon.ServerThrow — `prefabToThrow` at the NPC's eyes, `SetCreatorEntity`, then
/// `Spawn` (`TimedExplosive.ServerInit`: the fuse). Pinned: the pose (vanilla's first snapshot,
/// its velocity aimed by the AI) and, when vanilla's stream has it, the explosion's time.
#[crate::probe::hit]
pub fn throw(world: &mut World, thrower: Entity, p: &ThrowPin) {
    let id = NetId(p.uid);
    if world.resource::<NetIndex>().0.contains_key(&id) {
        return tracing::warn!("pins: npc throw uid {} is taken; not thrown", p.uid);
    }
    world.resource_mut::<NetIds>().register(id);
    let at = Vec3::new(p.pos[0], p.pos[1], p.pos[2]);
    let rot = Vec3::new(p.rot[0], p.rot[1], p.rot[2]);
    let Some(e) = spawn::create_prefab_as(world, Some(id), p.prefab, at, rot, Vec3::new(1.0, 1.0, 1.0)) else {
        return tracing::warn!("pins: npc throw {} prefab {} unknown", p.uid, p.prefab);
    };
    if p.group != 0 {
        switch_group(world, e, p.group);
    }
    let timed = world.resource::<Prefabs>().get(p.prefab).is_some_and(|i| i.is("TimedExplosive"));
    if timed {
        world.entity_mut(e).insert(Explosive::new(Some(thrower)));
    }
    let body = Body::new(world, e, PVec3::ZERO);
    world.entity_mut(e).insert(body);
    if timed {
        explosive::server_init(world, e);
        let now = world.resource::<SimTime>().seconds();
        if let (Some(boom), Some(mut x)) = (p.boom, world.get_mut::<Explosive>(e)) {
            x.explode_at = Some(now + (boom - p.t).max(0.0) as f32);
        }
    }
    network::send_network_update_immediate(world, e);
}
