//! `BaseEntity.saveList`: what `SaveRestore.WriteEntities` writes, in vanilla's iteration order of
//! that `HashSet` (reference source: entries in slot order, a removed slot reused first by the
//! next add, everything reset when it empties). `Networkable`'s hooks keep it; a record the server
//! does not run (a deferred type) holds its slot as `Dormant` and is written back as it loaded.

use std::collections::{HashMap, HashSet};

use bevy_ecs::lifecycle::HookContext;
use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::entity::Networkable;
use crate::truth::Prefabs;

/// Types vanilla never writes (`enableSaving` off on the prefab) — inferred: none occurs in a
/// vanilla save (out/m2*, out/proto-sav). Per prefab, the truth dir's unsaved.json adds the
/// bundles' own flags (`Prefabs::saving_off`).
/// Gotcha: AI NPCs (`ScarecrowNPC`, `HumanNPC`) are prefabs with saving off; shopkeepers save.
const UNSAVED: &[&str] = &["CollectibleEntity", "OreHotSpot", "TreeMarker", "ScarecrowNPC", "HumanNPC"];

/// `enableSaving` off on this one entity (a template child whose prefab vanilla never saves, e.g.
/// a vending machine's map marker); must be in the spawn bundle, before `on_add` runs.
#[derive(Component, Debug, Clone, Copy)]
pub struct Unsaved;

#[derive(Debug, Clone)]
pub enum Slot {
    Live(Entity),
    Dormant(Box<ProtoEntity>),
}

#[derive(Resource, Debug, Default)]
pub struct SaveList {
    slots: Vec<Option<Slot>>,
    free: Vec<usize>,
    live: HashMap<Entity, usize>,
    count: usize,
    /// `couldSaveOriginally` set (`enableSaving` at ServerInit); a set here, not a component,
    /// so no entity changes archetype (query order).
    original: HashSet<Entity>,
}

impl SaveList {
    /// `HashSet.Add` (`AddIfNotPresent`).
    pub fn add(&mut self, slot: Slot) {
        let i = match self.free.pop() {
            Some(i) => i,
            None => {
                self.slots.push(None);
                self.slots.len() - 1
            }
        };
        if let Slot::Live(e) = slot {
            self.live.insert(e, i);
        }
        self.slots[i] = Some(slot);
        self.count += 1;
    }

    /// `HashSet.Remove` — the last removal resets the slots (`m_lastIndex = 0`).
    pub fn remove(&mut self, e: Entity) {
        let Some(i) = self.live.remove(&e) else {
            return;
        };
        self.slots[i] = None;
        self.count -= 1;
        if self.count == 0 {
            self.slots.clear();
            self.free.clear();
        } else {
            self.free.push(i);
        }
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Enumeration order.
    pub fn iter(&self) -> impl Iterator<Item = &Slot> {
        self.slots.iter().flatten()
    }

    pub fn contains(&self, e: Entity) -> bool {
        self.live.contains_key(&e)
    }

    /// `couldSaveOriginally` of `e`.
    pub fn could_save_originally(&self, e: Entity) -> bool {
        self.original.contains(&e)
    }

    pub fn set_could_save_originally(&mut self, e: Entity, v: bool) {
        if v {
            self.original.insert(e);
        } else {
            self.original.remove(&e);
        }
    }

    /// The dormant record of net id `uid`.
    pub fn dormant_mut(&mut self, uid: u64) -> Option<&mut ProtoEntity> {
        self.slots.iter_mut().flatten().find_map(|s| match s {
            Slot::Dormant(r) if r.base_networkable.as_deref().is_some_and(|n| n.uid.0 == uid) => Some(&mut **r),
            _ => None,
        })
    }
}

/// Whether vanilla saves an entity of this prefab (unknown prefabs: yes).
pub fn saves_prefab(prefabs: Option<&Prefabs>, prefab: u32) -> bool {
    prefabs
        .and_then(|p| p.get(prefab))
        .is_none_or(|info| !UNSAVED.iter().any(|t| info.is(t)) && !prefabs.is_some_and(|p| p.saving_off(prefab)))
}

/// port: BaseEntity.ServerInit's `saveList.Add` — on `Networkable` insert (spawn).
#[crate::probe::hit]
pub fn on_add(mut world: DeferredWorld, ctx: HookContext) {
    let Some(prefab) = world.get::<Networkable>(ctx.entity).map(|n| n.prefab_id) else {
        return;
    };
    if world.get::<Unsaved>(ctx.entity).is_some() || !saves_prefab(world.get_resource::<Prefabs>(), prefab) {
        return;
    }
    if let Some(mut list) = world.get_resource_mut::<SaveList>() {
        list.add(Slot::Live(ctx.entity));
    }
}

/// port: BaseEntity.DoServerDestroy's `saveList.Remove` — on despawn.
#[crate::probe::hit]
pub fn on_remove(mut world: DeferredWorld, ctx: HookContext) {
    if let Some(mut list) = world.get_resource_mut::<SaveList>() {
        list.remove(ctx.entity);
        list.original.remove(&ctx.entity);
    }
}

/// BaseEntity.ServerInit's `couldSaveOriginally = enableSaving` (`lifecycle::server_init`).
pub fn note_could_save(world: &mut World, e: Entity) {
    let saves = super::held_saving::saves(world, e);
    if let Some(mut list) = world.get_resource_mut::<SaveList>() {
        list.set_could_save_originally(e, saves);
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "couldSaveOriginally",
        read: |w, e| {
            w.get::<Networkable>(e)?;
            Some(crate::probe::V::Bool(w.get_resource::<SaveList>().is_some_and(|l| l.could_save_originally(e))))
        },
        set: Some(|w, e, v| {
            let v = v.as_bool().ok_or("not a bool")?;
            w.get_resource_mut::<SaveList>().ok_or("no save list")?.set_could_save_originally(e, v);
            Ok(())
        }),
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "enableSaving",
        read: |w, e| {
            w.get::<Networkable>(e)?;
            let off = w.get::<Unsaved>(e).is_some();
            // TODO(exact): off by ours' prefab lists alone isn't known to be vanilla's runtime flag
            (off || super::held_saving::saves(w, e)).then_some(crate::probe::V::Bool(!off))
        },
        set: Some(|w, e, v| {
            let on = v.as_bool().ok_or("not a bool")?;
            if on {
                add_live(w, e);
            } else if super::held_saving::saves(w, e) {
                w.entity_mut(e).insert(Unsaved);
            }
            (super::held_saving::saves(w, e) == on).then_some(()).ok_or_else(|| crate::vector::fields::UNMODELLED.into())
        }),
    }
}

/// port: BaseEntity.EnableSaving(bool) (false) — `e` leaves the save list for good.
#[crate::probe::hit]
pub fn disable_saving(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(Unsaved);
    if let Some(mut list) = world.get_resource_mut::<SaveList>() {
        list.remove(e);
    }
}

/// port: BaseEntity.EnableSaving(bool) (true) — whatever its prefab says.
#[crate::probe::hit]
pub fn add_live(world: &mut World, e: Entity) {
    world.entity_mut(e).remove::<Unsaved>();
    if let Some(mut list) = world.get_resource_mut::<SaveList>().filter(|l| !l.contains(e)) {
        list.add(Slot::Live(e));
    }
}

/// A loaded record the server keeps without running it (`entity::saved`'s deferred types).
pub fn add_dormant(world: &mut World, record: &ProtoEntity) {
    world
        .get_resource_or_init::<SaveList>()
        .add(Slot::Dormant(Box::new(record.clone())));
}
