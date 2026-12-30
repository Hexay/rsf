//! Where an entity's parenting triggers live (a player's on `Player`, a dropped item's on `WorldItem`: no component is
//! added), and the dropped items inside the triggers.
//! TODO(exact): corpses, dropped backpacks, vehicles, NPCs and thrown projectiles have no place for theirs yet, so
//! nothing parents them

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::{Geom, Vec3 as PVec3};

use super::trigger::{Contact, Contacts, triggers};
use crate::entity::net_cached::with_query;
use crate::entity::player::Player;
use crate::entity::world_item::WorldItem;
use crate::entity::Networkable;
use crate::item_physics::parented::is_kinematic;
use crate::physics::Physics;

pub(super) fn of(world: &World, e: Entity) -> Option<&Contacts> {
    match world.get::<Player>(e) {
        Some(p) => Some(&p.parent_triggers),
        None => world.get::<WorldItem>(e).map(|w| &w.3.contacts),
    }
}

pub(super) fn inside(world: &World, e: Entity) -> Vec<Contact> {
    of(world, e).map(|c| c.inside.clone()).unwrap_or_default()
}

pub(super) fn get_mut(world: &mut World, e: Entity) -> Option<Mut<'_, Contacts>> {
    if world.get::<Player>(e).is_some() {
        return world.get_mut::<Player>(e).map(|p| p.map_unchanged(|p| &mut p.parent_triggers));
    }
    world.get_mut::<WorldItem>(e).map(|w| w.map_unchanged(|w| &mut w.3.contacts))
}

/// Every player and dropped item in a parenting trigger or in `found`, by net id.
pub(super) fn touched(world: &mut World, found: &[(Entity, Entity, usize)]) -> Vec<Entity> {
    let is_in = |e: Entity, c: &Contacts| !c.inside.is_empty() || found.iter().any(|f| f.0 == e);
    let mut v: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &Player), (), _>(world, |q, world| {
        q.iter(world).filter(|(e, _, p)| is_in(*e, &p.parent_triggers)).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    v.extend(with_query::<(Entity, &Networkable, &WorldItem), (), _>(world, |q, world| {
        q.iter(world).filter(|(e, _, w)| is_in(*e, &w.3.contacts)).map(|(e, n, _)| (n.id.0, e)).collect::<Vec<_>>()
    }));
    v.sort_unstable();
    v.into_iter().map(|(_, e)| e).collect()
}

/// `LastTriggerWorldPos` of the trigger as any content holds it.
pub(super) fn last_pos(world: &mut World, host: Entity, i: usize) -> Option<PVec3> {
    let at = |c: &Contacts| c.inside.iter().find(|c| c.host == host && c.trigger == i).map(|c| c.last_pos);
    with_query::<&Player, (), _>(world, |q, world| q.iter(world).find_map(|p| at(&p.parent_triggers)))
        .or_else(|| with_query::<&WorldItem, (), _>(world, |q, world| q.iter(world).find_map(|w| at(&w.3.contacts))))
}

/// The dropped items whose world model touches a trigger that looks at their layer.
/// Gotcha: an inactive item's collider is on a layer no trigger sees, so its exit is ignored (`InterestedInObjectExitOnly`):
/// it stays in the contents ([`stays`]).
pub(super) fn item_overlaps(world: &mut World, hosts: &[(u64, Entity)]) -> Vec<(Entity, Entity, usize)> {
    let items: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable), With<WorldItem>, _>(world, |q, w| q.iter(w).map(|(e, n)| (n.id.0, e)).collect());
    if items.is_empty() {
        return Vec::new();
    }
    let phys = world.resource::<Physics>().clone();
    let mut shapes: Vec<(Entity, usize, Geom)> = Vec::new();
    for &(_, host) in hosts {
        for (i, t) in triggers(world, host).iter().enumerate().filter(|(_, t)| t.interest_layers & (1 << layer::PHYSICS_DEBRIS) != 0) {
            shapes.extend(super::checks::shape(world, &phys, host, t).map(|g| (host, i, g)));
        }
    }
    let mut out = Vec::new();
    for (_, e) in items {
        if shapes.is_empty() || is_kinematic(world, e) {
            continue;
        }
        let Some(model) = crate::item_physics::world_model::model_of(world, e) else { continue };
        let (pos, rot) = crate::entity::bounds::world_frame(world, e);
        let parts = phys.world_models.placed_parts(model, pos, rot, PVec3::ONE);
        // TODO(exact): GetComponentInChildren's first collider only sets childCollider; every part enters, as here
        for (host, i, shape) in &shapes {
            if parts.iter().any(|p| near(shape, &p.geom) && shape.touches(&p.geom)) {
                out.push((e, *host, *i));
            }
        }
    }
    out
}

fn near(a: &Geom, b: &Geom) -> bool {
    let (a, b) = (a.aabb(), b.aabb());
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y && a.min.z <= b.max.z && b.min.z <= a.max.z
}

/// Whether a trigger can't see `e` leave.
pub(super) fn stays(world: &World, e: Entity) -> bool {
    is_kinematic(world, e)
}
