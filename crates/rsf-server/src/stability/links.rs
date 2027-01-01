//! `EntityLink`s: one per socket of a socketed entity, connected to matching sockets of its
//! neighbours (`BaseEntity.LinkToNeighbours`), cleared when either side is destroyed.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_physics::Vec3;

use super::defs::BlockDef;
use super::near::Near;
use super::socket::{Pose, can_connect};
use crate::entity::bounds::{EntityScale, rotation_of, world_bounds};
use crate::entity::saved::Restored;
use crate::entity::{Networkable, Transform};
use crate::weapons::world_object::Parented;

/// One `EntityLink`: the other entities' links it is connected to, as (entity, socket index).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Link {
    pub connections: Vec<(Entity, usize)>,
}

/// `BaseEntity.links` and `linkedToNeighbours`; `links[i]` is `def.sockets[i]`'s link.
#[derive(Component, Debug, Clone)]
#[component(on_remove = free_on_remove)]
pub struct Links {
    pub def: Arc<BlockDef>,
    pub links: Vec<Link>,
    pub linked_to_neighbours: bool,
    /// How far its bounds reach from its position at most, whatever its rotation ([`reach_of`]); infinite: not known.
    pub reach: f32,
}

impl Links {
    /// port: BaseEntity.InitEntityLinks — one empty link per socket.
    #[crate::probe::hit]
    pub fn new(def: Arc<BlockDef>) -> Self {
        let links = vec![Link::default(); def.sockets.len()];
        Self {
            def,
            links,
            linked_to_neighbours: false,
            reach: f32::INFINITY,
        }
    }

    /// port: EntityLink.IsOccupied — a monogamous socket holds one connection.
    #[crate::probe::hit]
    pub fn is_occupied(&self, i: usize) -> bool {
        let capacity = if self.def.sockets[i].monogamous {
            1
        } else {
            usize::MAX
        };
        self.links[i].connections.len() >= capacity
    }
}

/// `Rust.Application.isLoadingSave`: links are not made while a save loads (`GetEntityLinks`).
#[derive(Resource, Debug, Default)]
pub struct LoadingSave;

pub fn pose(world: &World, e: Entity) -> Option<Pose> {
    let tf = world.get::<crate::entity::Transform>(e)?;
    Some(Pose {
        position: tf.position.into(),
        rotation: rotation_of(world, e),
    })
}

/// port: BaseEntity.GetEntityLinks — links to the neighbours first if it never has.
#[crate::probe::hit]
pub fn entity_links(world: &mut World, e: Entity, link_to_neighbours: bool) {
    if world.contains_resource::<LoadingSave>() {
        return;
    }
    let linked = world.get::<Links>(e).is_none_or(|l| l.linked_to_neighbours);
    if !linked && link_to_neighbours {
        link_to_neighbours_of(world, e, None);
    }
}

/// port: BaseEntity.LinkToNeighbours — `Vis.Entities(bounds centre, |extents| + 1)`; candidates
/// in net id order (vanilla: the physics overlap's order). `near`: of all socketed entities as they stand.
#[crate::probe::hit]
pub fn link_to_neighbours_of(world: &mut World, e: Entity, near: Option<&Near>) {
    let Some(l) = world.get_mut::<Links>(e).map(|mut l| {
        l.linked_to_neighbours = true;
        l.links.len()
    }) else {
        return;
    };
    if l == 0 {
        return;
    }
    let (centre, radius) = sphere_of(world, e);
    for other in socketed_in_sphere(world, centre, radius, near) {
        link_to_entity(world, e, other);
    }
}

/// The `Vis.Entities` sphere of an entity's world bounds.
pub(super) fn sphere_of(world: &World, e: Entity) -> (Vec3, f32) {
    match world_bounds(world, e) {
        Some(obb) => (obb.position, obb.extents.length() + 1.0),
        None => (pose(world, e).map_or(Vec3::ZERO, |p| p.position), 1.0),
    }
}

/// Entities with `Links` whose bounds touch the sphere, by net id (`Vis.Entities` stand-in:
/// world bounds for colliders).
pub(super) fn socketed_in_sphere(world: &mut World, centre: Vec3, radius: f32, near: Option<&Near>) -> Vec<Entity> {
    let mut found: Vec<(u64, Entity)> = match near {
        Some(near) => near.around(centre, radius).into_iter().filter_map(|e| Some((world.get::<Networkable>(e)?.id.0, e))).collect(),
        None => within_reach(world, centre, radius),
    };
    found.retain(|&(_, e)| {
        let d = match world_bounds(world, e) {
            Some(obb) => obb.distance(centre),
            None => pose(world, e).map_or(f32::MAX, |p| (p.position - centre).length()),
        };
        d <= radius
    });
    found.sort_unstable();
    found.into_iter().map(|(_, e)| e).collect()
}

/// [`Links::reach`] of `e`. A parent's child and a player boat (its bounds follow its blocks) have none.
pub(super) fn reach_of(world: &World, e: Entity) -> f32 {
    let boat = world.get::<Restored>(e).is_some_and(|r| r.0.player_boat.is_some());
    if boat || crate::children::parent_of(world, e).is_some() {
        return f32::INFINITY;
    }
    let (Some(obb), Some(p)) = (world_bounds(world, e), pose(world, e)) else { return 0.0 };
    (obb.position - p.position).length() + obb.extents.length()
}

/// Every socketed entity but those whose position alone rules them out, each with its net id.
fn within_reach(world: &mut World, centre: Vec3, radius: f32) -> Vec<(u64, Entity)> {
    /// Over the rounding of a distance at the map's edge.
    const MARGIN: f32 = 0.1;
    let mut all = world.query::<(Entity, &Networkable, &Links, Option<&Transform>, Has<Parented>, Has<EntityScale>)>();
    let far = |l: &Links, t: Option<&Transform>| {
        let most = radius + l.reach + MARGIN;
        t.is_some_and(|t| (Vec3::from(t.position) - centre).length_squared() > most * most)
    };
    all.iter(world).filter(|&(_, _, l, t, parented, scaled)| parented || scaled || !far(l, t)).map(|(e, n, ..)| (n.id.0, e)).collect()
}

/// port: BaseEntity.LinkToEntity — every free socket pair that `CanConnect`, linked both ways.
#[crate::probe::hit]
fn link_to_entity(world: &mut World, a: Entity, b: Entity) {
    if a == b {
        return;
    }
    let (Some(pa), Some(pb)) = (pose(world, a), pose(world, b)) else {
        return;
    };
    let (Some(da), Some(db)) = (
        world.get::<Links>(a).map(|l| l.def.clone()),
        world.get::<Links>(b).map(|l| l.def.clone()),
    ) else {
        return;
    };
    for (i, sa) in da.sockets.iter().enumerate() {
        for (j, sb) in db.sockets.iter().enumerate() {
            let free = |w: &World, e: Entity, k: usize| {
                w.get::<Links>(e).is_some_and(|l| !l.is_occupied(k))
            };
            if !free(world, a, i) || !free(world, b, j) || !can_connect(sa, pa, sb, pb) {
                continue;
            }
            add(world, a, i, (b, j));
            add(world, b, j, (a, i));
        }
    }
}

fn add(world: &mut World, e: Entity, i: usize, to: (Entity, usize)) {
    if let Some(mut l) = world.get_mut::<Links>(e)
        && !l.links[i].connections.contains(&to)
    {
        l.links[i].connections.push(to);
    }
}

/// port: EntityLinkEx.ClearLinks — every connection undone on both sides; the links stay.
#[crate::probe::hit]
pub fn clear_links(world: &mut DeferredWorld, e: Entity) {
    let Some(mut links) = world
        .get_mut::<Links>(e)
        .map(|mut l| std::mem::take(&mut l.links))
    else {
        return;
    };
    for (i, link) in links.iter_mut().enumerate() {
        for (other, j) in link.connections.drain(..) {
            if let Some(mut ol) = world.get_mut::<Links>(other) {
                ol.links[j].connections.retain(|&c| c != (e, i));
            }
        }
    }
    if let Some(mut l) = world.get_mut::<Links>(e) {
        l.links = links;
    }
}

/// port: BaseEntity.RefreshEntityLinks — after the entity moved or turned (BuildingBlock.DoRotation).
#[crate::probe::hit]
pub fn refresh_entity_links(world: &mut World, e: Entity, near: Option<&Near>) {
    clear_links(&mut DeferredWorld::from(&mut *world), e);
    link_to_neighbours_of(world, e, near);
}

/// port: BaseEntity.FreeEntityLinks — on despawn (`DestroyShared`), plus
/// `StabilityEntity.DoServerDestroy`'s `UpdateSurroundingEntities` (`super::queue`).
#[crate::probe::hit]
fn free_on_remove(mut world: DeferredWorld, ctx: bevy_ecs::lifecycle::HookContext) {
    super::queue::update_surrounding_entities_deferred(&mut world, ctx.entity);
    crate::building::skin::queue_neighbours_on_destroy(&mut world, ctx.entity);
    clear_links(&mut world, ctx.entity);
}
