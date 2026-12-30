//! Where an entity's parenting triggers live (a player's on `Player`, a dropped item's on `WorldItem`, a corpse's or a
//! dropped container's as its own component), and which of the last three are inside the triggers.
//! TODO(exact): vehicles, NPCs and thrown projectiles have no place for theirs yet, so nothing parents them

use bevy_ecs::prelude::*;
use rsf_physics::layers::{Layer, layer};
use rsf_physics::{Geom, Vec3 as PVec3};

use super::trigger::{Contact, Contacts, triggers};
use crate::entity::Networkable;
use crate::entity::colliders::EntityColliders;
use crate::entity::net_cached::with_query;
use crate::entity::player::Player;
use crate::entity::world_item::WorldItem;
use crate::item_physics::parented::is_kinematic;
use crate::physics::Physics;

/// `BaseEntity.triggers` of a corpse or a dropped container, made with it and never removed.
pub fn server_init(world: &mut World, e: Entity) {
    use crate::deployable::ctx::is;
    if world.get::<Contacts>(e).is_none() && (is(world, e, "BaseCorpse") || is(world, e, "DroppedItemContainer")) {
        world.entity_mut(e).insert(Contacts::default());
    }
}

pub(super) fn of(world: &World, e: Entity) -> Option<&Contacts> {
    if let Some(p) = world.get::<Player>(e) {
        return Some(&p.parent_triggers);
    }
    world.get::<WorldItem>(e).map(|w| &w.3.contacts).or_else(|| world.get::<Contacts>(e))
}

pub(super) fn inside(world: &World, e: Entity) -> Vec<Contact> {
    of(world, e).map(|c| c.inside.clone()).unwrap_or_default()
}

pub(super) fn get_mut(world: &mut World, e: Entity) -> Option<Mut<'_, Contacts>> {
    if world.get::<Player>(e).is_some() {
        return world.get_mut::<Player>(e).map(|p| p.map_unchanged(|p| &mut p.parent_triggers));
    }
    if world.get::<WorldItem>(e).is_some() {
        return world.get_mut::<WorldItem>(e).map(|w| w.map_unchanged(|w| &mut w.3.contacts));
    }
    world.get_mut::<Contacts>(e)
}

/// Every content in a parenting trigger or in `found`, by net id.
pub(super) fn touched(world: &mut World, found: &[(Entity, Entity, usize)]) -> Vec<Entity> {
    let is_in = |e: Entity, c: &Contacts| !c.inside.is_empty() || found.iter().any(|f| f.0 == e);
    let mut v: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &Player), (), _>(world, |q, world| {
        q.iter(world).filter(|(e, _, p)| is_in(*e, &p.parent_triggers)).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    v.extend(with_query::<(Entity, &Networkable, &WorldItem), (), _>(world, |q, world| {
        q.iter(world).filter(|(e, _, w)| is_in(*e, &w.3.contacts)).map(|(e, n, _)| (n.id.0, e)).collect::<Vec<_>>()
    }));
    v.extend(with_query::<(Entity, &Networkable, &Contacts), (), _>(world, |q, world| {
        q.iter(world).filter(|(e, _, c)| is_in(*e, c)).map(|(e, n, _)| (n.id.0, e)).collect::<Vec<_>>()
    }));
    v.sort_unstable();
    v.into_iter().map(|(_, e)| e).collect()
}

/// `LastTriggerWorldPos` of the trigger as any content holds it.
pub(super) fn last_pos(world: &mut World, host: Entity, i: usize) -> Option<PVec3> {
    let at = |c: &Contacts| c.inside.iter().find(|c| c.host == host && c.trigger == i).map(|c| c.last_pos);
    with_query::<&Player, (), _>(world, |q, world| q.iter(world).find_map(|p| at(&p.parent_triggers)))
        .or_else(|| with_query::<&WorldItem, (), _>(world, |q, world| q.iter(world).find_map(|w| at(&w.3.contacts))))
        .or_else(|| with_query::<&Contacts, (), _>(world, |q, world| q.iter(world).find_map(at)))
}

/// The dropped items, corpses and dropped containers whose colliders touch a trigger that looks at their layer.
/// Gotcha: an inactive item's collider is on a layer no trigger sees, so its exit is ignored (`InterestedInObjectExitOnly`):
/// it stays in the contents ([`stays`]).
pub(super) fn body_overlaps(world: &mut World, hosts: &[(u64, Entity)]) -> Vec<(Entity, Entity, usize)> {
    type Bodies = Or<(With<WorldItem>, With<Contacts>)>;
    let bodies: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable), Bodies, _>(world, |q, w| q.iter(w).map(|(e, n)| (n.id.0, e)).collect());
    if bodies.is_empty() {
        return Vec::new();
    }
    let phys = world.resource::<Physics>().clone();
    let mut shapes: Vec<(Entity, usize, i32, Geom)> = Vec::new();
    for &(_, host) in hosts {
        for (i, t) in triggers(world, host).iter().enumerate() {
            shapes.extend(super::checks::shape(world, &phys, host, t).map(|g| (host, i, t.interest_layers, g)));
        }
    }
    let mut out = Vec::new();
    for (_, e) in bodies {
        if shapes.is_empty() || is_kinematic(world, e) {
            continue;
        }
        let parts = colliders(world, &phys, e);
        // TODO(exact): GetComponentInChildren's first collider only sets childCollider; every part enters, as here
        for (host, i, interest, shape) in &shapes {
            if parts.iter().any(|(on, g)| interest & (1 << on) != 0 && near(shape, g) && shape.touches(g)) {
                out.push((e, *host, *i));
            }
        }
    }
    out
}

/// `e`'s own colliders where it stands, each with its layer.
fn colliders(world: &World, phys: &Physics, e: Entity) -> Vec<(Layer, Geom)> {
    if world.get::<WorldItem>(e).is_none() {
        let held = world.get::<EntityColliders>(e).map_or(&[][..], |c| &c.0);
        return held.iter().filter_map(|h| phys.world.dynamic(*h)).map(|c| (c.layer, c.geom.clone())).collect();
    }
    let Some(model) = crate::item_physics::world_model::model_of(world, e) else { return Vec::new() };
    let (pos, rot) = crate::entity::bounds::world_frame(world, e);
    phys.world_models.placed_parts(model, pos, rot, PVec3::ONE).into_iter().map(|p| (layer::PHYSICS_DEBRIS, p.geom)).collect()
}

fn near(a: &Geom, b: &Geom) -> bool {
    let (a, b) = (a.aabb(), b.aabb());
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y && a.min.z <= b.max.z && b.min.z <= a.max.z
}

/// Whether a trigger can't see `e` leave.
pub(super) fn stays(world: &World, e: Entity) -> bool {
    is_kinematic(world, e)
}
