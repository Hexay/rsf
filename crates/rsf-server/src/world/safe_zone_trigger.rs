//! port: TriggerSafeZone membership of players (`BaseEntity.triggers`): each physics step's
//! enter/leave of the zones' trigger volumes against the server player colliders (a trigger
//! contact, not a query), and `BaseEntity.InSafeZone` over it. The contacts live on the player
//! (`Player::safe_zones`): no component or resource is added. BaseNPC2 asks by bounds instead
//! (`safe_zones::is_bounds_inside`).

use bevy_ecs::prelude::*;
use rsf_physics::layers::mask::SERVER_PLAYERS;
use rsf_physics::vanilla::Obb;
use rsf_physics::{QueryFilter, Volume};

use super::safe_zones::{SafeZone, SafeZones, Shape};
use crate::entity::net_cached::with_query;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex};
use crate::physics::Physics;

/// The `allSafeZones` indices whose trigger holds the player, and the previous step's overlap.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contacts {
    pub inside: Vec<usize>,
    seen: Vec<usize>,
}

/// The trigger collider's world volume (the dump's bounds centre and scaled radius for spheres).
fn volume(z: &SafeZone) -> Volume {
    match z.shape {
        Shape::Sphere(_) => Volume::Sphere { center: z.center, radius: z.radius },
        Shape::Box(b) => {
            let o = Obb::new(z.position, z.lossy_scale, z.rotation, b);
            Volume::Box(rsf_physics::Obb { center: o.position, rotation: o.rotation, half: o.extents })
        }
    }
}

/// Per frame after the vehicles moved: on a physics step, the players' zone enter/leave from the
/// previous step's overlap (as `parent::trigger::frame`).
pub fn frame(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let zones: Vec<Volume> = world.get_resource::<SafeZones>().map(|z| z.0.iter().map(volume).collect()).unwrap_or_default();
    let phys = world.resource::<Physics>().clone();
    let mut found: Vec<(Entity, usize)> = Vec::new();
    for (i, v) in zones.iter().enumerate() {
        let mut refs = Vec::new();
        phys.world.trigger_overlap(v, &QueryFilter::mask(SERVER_PLAYERS), &mut refs);
        for owner in refs.into_iter().filter_map(|r| phys.world.describe(r).map(|(_, o)| o)) {
            if let Some(&p) = world.resource::<NetIndex>().0.get(&NetId(owner))
                && !found.contains(&(p, i))
            {
                found.push((p, i));
            }
        }
    }
    with_query::<(Entity, &mut Player), (), _>(world, |q, world| {
        for (e, mut p) in q.iter_mut(world) {
            let now: Vec<usize> = found.iter().filter(|f| f.0 == e).map(|f| f.1).collect();
            if p.safe_zones.inside == p.safe_zones.seen && p.safe_zones.seen == now {
                continue;
            }
            let c = &mut p.safe_zones;
            c.inside = std::mem::replace(&mut c.seen, now);
        }
    });
}

/// port: BaseEntity.InSafeZone (BasePlayer: server side) — a zone trigger holding `e` whose
/// height checks pass at its position.
#[crate::probe::hit]
pub fn in_safe_zone(world: &World, e: Entity) -> bool {
    let Some(p) = world.get::<Player>(e).filter(|p| !p.safe_zones.inside.is_empty()) else { return false };
    let Some(zones) = world.get_resource::<SafeZones>() else { return false };
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    p.safe_zones.inside.iter().filter_map(|&i| zones.0.get(i)).any(|z| z.passes_height_checks(pos))
}
