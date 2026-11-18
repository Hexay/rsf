//! port: TriggerSafeZone membership (`BaseEntity.triggers`): each physics step's enter/leave of
//! the zones' trigger volumes against the colliders on their interest layers (a trigger contact,
//! not a query), and `BaseEntity.InSafeZone` over it. The contacts live on the player
//! (`Player::safe_zones`) or the vehicle (`Vehicle::safe_zones`): no component or resource is
//! added. BaseNPC2 asks by bounds instead (`safe_zones::is_bounds_inside`).

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::Obb;
use rsf_physics::{QueryFilter, Volume};

use super::safe_zones::{SafeZone, SafeZones, Shape};
use crate::entity::net_cached::with_query;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex};
use crate::physics::Physics;
use crate::vehicle::Vehicle;

/// Every monument `TriggerSafeZone`'s `interestLayers`: Vehicle World (15) + Player Server (17)
/// (`rsf-assets-scan --behaviour TriggerSafeZone`; the `IncludePlayerBoats` ones are bootstrap's).
const INTEREST: i32 = 163_840;

/// The `allSafeZones` indices whose trigger holds the entity, and the previous step's overlap.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contacts {
    pub inside: Vec<usize>,
    seen: Vec<usize>,
}

impl Contacts {
    /// Nothing to advance (checked through `&self`: no change detection).
    fn settled(&self, now: &[usize]) -> bool {
        self.inside == self.seen && self.seen == now
    }

    /// This step's overlap `now`: the previous one becomes `inside`. True when `inside` changed.
    fn advance(&mut self, now: Vec<usize>) -> bool {
        let before = std::mem::replace(&mut self.inside, std::mem::replace(&mut self.seen, now));
        before != self.inside
    }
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

/// Each entity whose colliders on the zones' interest layers overlap a zone's trigger, with the
/// zone's `allSafeZones` index.
pub fn overlaps(world: &World) -> Vec<(Entity, usize)> {
    let zones: Vec<Volume> = world.get_resource::<SafeZones>().map(|z| z.0.iter().map(volume).collect()).unwrap_or_default();
    let phys = world.resource::<Physics>().clone();
    let mut found: Vec<(Entity, usize)> = Vec::new();
    for (i, v) in zones.iter().enumerate() {
        let mut refs = Vec::new();
        phys.world.trigger_overlap(v, &QueryFilter::mask(INTEREST), &mut refs);
        for owner in refs.into_iter().filter_map(|r| phys.world.describe(r).map(|(_, o)| o)) {
            if let Some(&p) = world.resource::<NetIndex>().0.get(&NetId(owner))
                && !found.contains(&(p, i))
            {
                found.push((p, i));
            }
        }
    }
    found
}

/// Per frame after the vehicles moved: on a physics step, the players' and vehicles' zone
/// enter/leave from the previous step's overlap (as `parent::trigger::frame`).
pub fn frame(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let found = overlaps(world);
    let now =|e: Entity| found.iter().filter(|f| f.0 == e).map(|f| f.1).collect::<Vec<usize>>();
    with_query::<(Entity, &mut Player), (), _>(world, |q, world| {
        for (e, mut p) in q.iter_mut(world) {
            let n = now(e);
            if !p.safe_zones.settled(&n) {
                p.safe_zones.advance(n);
            }
        }
    });
    let changed: Vec<Entity> = with_query::<(Entity, &mut Vehicle), (), _>(world, |q, world| {
        let mut changed = Vec::new();
        for (e, mut v) in q.iter_mut(world) {
            let n = now(e);
            if !v.safe_zones.settled(&n) && v.safe_zones.advance(n) {
                changed.push(e);
            }
        }
        changed
    });
    for e in changed {
        crate::vehicle::engine::attack::on_safe_zone_change(world, e);
    }
}

/// port: BaseEntity.InSafeZone (BasePlayer: server side) — a zone trigger holding `e` whose
/// height checks pass at its position.
#[crate::probe::hit]
pub fn in_safe_zone(world: &World, e: Entity) -> bool {
    let inside = world.get::<Player>(e).map(|p| &p.safe_zones.inside).or_else(|| world.get::<Vehicle>(e).map(|v| &v.safe_zones.inside));
    let Some(inside) = inside.filter(|i| !i.is_empty()) else { return false };
    let Some(zones) = world.get_resource::<SafeZones>() else { return false };
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    inside.iter().filter_map(|&i| zones.0.get(i)).any(|z| z.passes_height_checks(pos))
}

/// port: BaseNPC2.InSafeZone — `IsBoundsInsideSafeZone(WorldSpaceBounds())`; any other entity
/// answers through [`in_safe_zone`] (the virtual call's dispatch).
#[crate::probe::hit]
pub fn entity_in_safe_zone(world: &World, e: Entity) -> bool {
    if crate::animal::is(world, e) {
        return crate::entity::bounds::world_bounds(world, e).is_some_and(|b| super::safe_zones::is_bounds_inside(world, &b));
    }
    in_safe_zone(world, e)
}

#[cfg(test)]
mod tests {
    use super::Contacts;

    #[test]
    fn membership_lands_a_step_late() {
        let mut c = Contacts::default();
        assert!(c.settled(&[]));
        assert!(!c.advance(vec![0]));
        assert!(c.inside.is_empty());
        assert!(c.advance(vec![0]));
        assert_eq!(c.inside, [0]);
        assert!(c.settled(&[0]));
        assert!(!c.advance(vec![]));
        assert!(c.advance(vec![]));
        assert!(c.inside.is_empty());
    }
}
