//! The heli's per-frame work: `Update` (flight, rotation, spotlight, animation, think, retire,
//! network updates) and `FixedUpdate` (the impact check).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::{Convars, PatrolHeli, anim, data, death, flight, guns, realtime, states, targets, with_heli, wreck};
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;

/// Every heli but one spawned this frame, in net id order: the AI's `Update`, then the entity's.
pub fn update(world: &mut World) {
    let frame = world.resource::<crate::sim::SimTime>().frame;
    let mut helis: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &PatrolHeli), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, n, _)| n.creation_frame != frame).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    helis.sort_unstable_by_key(|h| h.0);
    for (_, e) in helis {
        with_heli(world, e, |world, h| tick(world, e, h));
        if world.get_mut::<PatrolHeli>(e).is_some_and(|mut h| std::mem::take(&mut h.natural_death)) {
            death::kill_of_natural_causes(world, e);
        }
        if world.get_entity(e).is_ok() {
            network_update(world, e);
        }
    }
    wreck::think(world);
}

/// Every heli's `FixedUpdate` (`death::physics_death_check`), then its physics step, on vanilla's
/// 1/16 s fixed steps (`clocks::fixed`).
pub fn fixed_update(world: &mut World) {
    crate::clocks::fixed::each_step(world, |world, _| {
        let helis: Vec<Entity> = with_query::<(Entity, &PatrolHeli), (), _>(world, |q, w| q.iter(w).map(|(e, _)| e).collect());
        for &e in &helis {
            with_heli(world, e, |world, h| death::physics_death_check(world, h));
        }
        for e in helis {
            with_heli(world, e, |world, h| super::parent::physics_step(world, e, h));
        }
    });
}

/// port: PatrolHelicopterAI.Update
#[crate::probe::hit]
fn tick(world: &mut World, e: Entity, h: &mut PatrolHeli) {
    targets::update_target_list(world, e, h);
    flight::move_to_destination(world, h);
    flight::update_rotation(world, h);
    // the hull is on the guns' and target traces' masks: they meet it where it stands now
    flight::write_pose(world, e, h);
    update_spotlight(world, h);
    let time = crate::determinism::start::time(world);
    let dt = world.resource::<crate::sim::SimTime>().delta;
    anim::update(&world.resource::<data::HeliData>().params.anim, h, time, dt);
    anim::update_last_position(h);
    states::think(world, e, h);
    guns::do_machine_guns(world, e, h);
    if (f64::from(time) - f64::from(h.restricted_since)) as f32 > 240.0 && h.restricted_patrol_size {
        h.restricted_patrol_size = false;
        h.restricted_since = time;
    }
    if !h.is_retiring && !h.is_dead {
        let life = world.resource::<Convars>().lifetime_minutes;
        let num = crate::math::mathf::max((f64::from(h.spawn_time) + f64::from(life) * 60.0) as f32, h.last_damage_time + 180.0);
        if realtime(world) > num {
            states::retire(world, h, e);
        }
    }
}

/// port: PatrolHelicopterAI.UpdateSpotlight
#[crate::probe::hit]
fn update_spotlight(world: &World, h: &mut PatrolHeli) {
    h.spotlight_target = if h.has_interest_zone {
        let z = h.interest_zone_origin;
        v3(z.x, world.resource::<crate::world::WorldInfo>().height.height(z.x, z.z), z.z)
    } else {
        PVec3::ZERO
    };
}

/// port: PatrolHelicopter.Update — a network update every 0.25 s of realtime.
#[crate::probe::hit]
fn network_update(world: &mut World, e: Entity) {
    let now = realtime(world);
    let Some(mut h) = world.get_mut::<PatrolHeli>(e) else { return };
    if now - h.last_network_update >= 0.25 {
        h.last_network_update = now;
        crate::entity::network::send_network_update_immediate(world, e);
    }
}
