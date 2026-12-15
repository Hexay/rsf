//! `BaseNetworkable.children` upkeep (BaseEntity.SetParent's RemoveChild, then AddChild): each parent
//! link of ours (`Parented`, `slots::Child`, `Held.owner`, `Player.parent`, `Mounted`, a restored record's
//! `parent`) puts the child on its parent's `NetChildren` when made, by component hook, and takes it
//! off when broken. Field-only re-parents and `children::parenting::set_parent` call [`relink`].
//! A restored record links on insert only if its parent is already loaded (BaseEntity.Load's
//! `Find`: a child saved before its parent is never added) and unlinks only on despawn (a record
//! dropped for `Held` keeps its place).
//! TODO(exact): hook links skip `OnChildAdded`/`OnChildRemoved` overrides (none ported yet); a
//! restored parent's ServerInit children follow its saved ones (vanilla: before them).

use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;

use crate::base::slots::Child;
use crate::entity::held::Held;
use crate::entity::networkable_port::{add_child, pull_child, push_child, remove_child};
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex};
use crate::weapons::world_object::Parented;

/// A component that parents its entity.
pub trait ParentLink: Component {
    fn linked(&self, world: &DeferredWorld) -> Option<Entity>;
}

pub fn on_link<T: ParentLink>(mut world: DeferredWorld, ctx: HookContext) {
    if let Some(p) = world.get::<T>(ctx.entity).and_then(|l| l.linked(&world)) {
        push_child(&mut world, p, ctx.entity);
    }
}

pub fn on_unlink<T: ParentLink>(mut world: DeferredWorld, ctx: HookContext) {
    if let Some(p) = world.get::<T>(ctx.entity).and_then(|l| l.linked(&world)) {
        pull_child(&mut world, p, ctx.entity);
    }
}

/// SetParent's list moves: off `old`, onto the end of `new` (the same parent included).
pub fn relink(world: &mut World, child: Entity, old: Option<Entity>, new: Option<Entity>) {
    if let Some(o) = old {
        remove_child(world, o, child);
    }
    if let Some(n) = new {
        add_child(world, n, child);
    }
}

/// [`relink`] for a parent link held as a net id.
pub fn relink_ids(world: &mut World, child: Entity, old: Option<NetId>, new: Option<NetId>) {
    let find = |id: Option<NetId>| id.and_then(|id| world.resource::<NetIndex>().0.get(&id).copied());
    let (old, new) = (find(old), find(new));
    relink(world, child, old, new);
}

/// `parent`'s children `v` (net id, entity) in `BaseNetworkable.children` order.
/// TODO(exact): a child missing from `NetChildren` (a link ours makes without a hook) goes last, by net id.
pub fn sort_in_add_order(world: &World, parent: Entity, v: &mut [(NetId, Entity)]) {
    let list = world.get::<crate::entity::networkable_port::NetChildren>(parent).map_or(&[][..], |c| &c.0[..]);
    v.sort_by_key(|&(id, e)| (list.iter().position(|&c| c == e).unwrap_or(usize::MAX), id));
}

fn by_id(world: &DeferredWorld, id: NetId) -> Option<Entity> {
    world.get_resource::<NetIndex>()?.0.get(&id).copied()
}

impl ParentLink for Parented {
    fn linked(&self, _: &DeferredWorld) -> Option<Entity> {
        Some(self.parent)
    }
}

impl ParentLink for Child {
    fn linked(&self, world: &DeferredWorld) -> Option<Entity> {
        by_id(world, self.parent)
    }
}

impl ParentLink for Held {
    fn linked(&self, world: &DeferredWorld) -> Option<Entity> {
        by_id(world, self.owner?)
    }
}

impl ParentLink for Player {
    fn linked(&self, _: &DeferredWorld) -> Option<Entity> {
        self.parent.map(|p| p.entity)
    }
}

impl ParentLink for crate::vehicle::mount::Mounted {
    fn linked(&self, _: &DeferredWorld) -> Option<Entity> {
        Some(self.seat)
    }
}

impl ParentLink for Restored {
    fn linked(&self, world: &DeferredWorld) -> Option<Entity> {
        by_id(world, NetId(self.0.parent.as_deref().filter(|p| p.uid.0 != 0)?.uid.0))
    }
}
