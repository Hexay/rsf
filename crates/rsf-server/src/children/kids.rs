//! The entities linked to each parent by `slots::Child`, `Parented` or a restored record's `parent`, kept by those
//! components' hooks: what [`super::parented_children`] and its kin would else scan the world for.
//! Gotcha: nothing may point a `parent` elsewhere in place, insert the component anew. One cleared in place (a
//! restored record's) leaves its entry, so every reader asks the child again.

use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rustc_hash::FxHashMap;

use super::links::{ParentLink, on_link};
use crate::base::slots::Child;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::weapons::world_object::Parented;

/// A parent as its child's component names it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParentKey {
    Id(NetId),
    Entity(Entity),
}

#[derive(Default)]
pub struct Kids(FxHashMap<ParentKey, Vec<Entity>>);

impl Kids {
    fn add(&mut self, key: ParentKey, child: Entity) {
        self.0.entry(key).or_default().push(child);
    }

    fn drop(&mut self, key: ParentKey, child: Entity) {
        let Some(kids) = self.0.get_mut(&key) else { return };
        // one entry for each component that names the parent
        if let Some(i) = kids.iter().position(|&e| e == child) {
            kids.swap_remove(i);
        }
        if kids.is_empty() {
            self.0.remove(&key);
        }
    }
}

/// The networkables that may hang under `parent`, or under the net id `id`; in no particular order, some twice.
pub fn candidates(world: &World, parent: Option<Entity>, id: Option<NetId>) -> impl Iterator<Item = (NetId, Entity)> + '_ {
    let kids = world.get_resource::<NetIndex>().map(|i| &i.1.kids.0);
    [parent.map(ParentKey::Entity), id.map(ParentKey::Id)]
        .into_iter()
        .flatten()
        .filter_map(move |key| kids?.get(&key))
        .flatten()
        .filter_map(|&e| Some((world.get::<Networkable>(e)?.id, e)))
}

/// Every parent named, with its children's entities (some no longer, see the gotcha).
pub(super) fn parents(world: &World) -> impl Iterator<Item = (Entity, &[Entity])> {
    world.get_resource::<NetIndex>().into_iter().flat_map(|index| {
        index.1.kids.0.iter().filter_map(|(key, kids)| {
            let parent = match key {
                ParentKey::Id(id) => *index.0.get(id)?,
                ParentKey::Entity(e) => *e,
            };
            Some((parent, kids.as_slice()))
        })
    })
}

pub trait Keyed: ParentLink {
    fn key(&self) -> Option<ParentKey>;
}

impl Keyed for Child {
    fn key(&self) -> Option<ParentKey> {
        Some(ParentKey::Id(self.parent))
    }
}

impl Keyed for Parented {
    fn key(&self) -> Option<ParentKey> {
        Some(ParentKey::Entity(self.parent))
    }
}

impl Keyed for Restored {
    fn key(&self) -> Option<ParentKey> {
        self.0.parent.as_deref().filter(|p| p.uid.0 != 0).map(|p| ParentKey::Id(NetId(p.uid.0)))
    }
}

fn with_kids<T: Keyed>(world: &mut DeferredWorld, child: Entity, f: impl FnOnce(&mut Kids, ParentKey, Entity)) {
    let Some(key) = world.get::<T>(child).and_then(T::key) else { return };
    if let Some(mut index) = world.get_resource_mut::<NetIndex>() {
        f(&mut index.1.kids, key, child);
    }
}

/// [`on_link`], and the child under its parent here.
pub fn on_insert<T: Keyed>(mut world: DeferredWorld, ctx: HookContext) {
    with_kids::<T>(&mut world, ctx.entity, Kids::add);
    on_link::<T>(world, ctx);
}

/// Replaced, removed or despawned.
pub fn on_discard<T: Keyed>(mut world: DeferredWorld, ctx: HookContext) {
    with_kids::<T>(&mut world, ctx.entity, Kids::drop);
}
