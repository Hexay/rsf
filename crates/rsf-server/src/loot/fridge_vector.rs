//! The vector harness's view of a RespawnableLootFridge: its refresh cycle fields and prefab
//! settings.

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use super::fridge::{Fridge, Settings, rearm, settings, state, update};
use crate::probe::{V, inventory};
use crate::vector::{Cx, FromProbe, Json, Vector};

fn this(world: &mut World, v: &Vector) -> Result<Entity, String> {
    Entity::from_probe(&mut Cx::new(world, v), "this")
}

/// `ServerInit` over the bench's mid-ServerInit save of a fresh spawn (as `io::tank_vector`): the
/// base chain by hand — `InitializeHealth(StartHealth())`, DecayEntity's variance draw,
/// ContainerIOEntity's `CreateInventory` (a new container uid, unless a restore's Load made it) — then the fridge's.
pub fn server_init(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    let prefab = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id);
    let start = prefab.and_then(|p| world.resource::<crate::truth::Prefabs>().get(p)?.start_health).ok_or("no startHealth")?;
    crate::combat::hurt::server_init(world, e);
    crate::combat::hurt::set_health(world, e, start);
    crate::rand::unpinned_range(world, "DecayEntity.ServerInit", 0.95, 1.0);
    // vanilla creates it only when `_inventory == null`: a restoring fridge's Load already made it (uid from the save);
    // the bench's container always has a uid, so the restore flag (`isRestoringFromSave`, set from pre) tells
    if !world.contains_resource::<crate::stability::LoadingSave>() {
        let uid = world.resource_mut::<crate::entity::NetIds>().take().0;
        world.get_mut::<super::LootInventory>(e).ok_or("no inventory")?.0.uid = uid;
    }
    super::fridge::server_init(world, e);
    Ok(None)
}

/// `DoServerDestroy` inside the Kill it was recorded in: the fridge's part, then IOEntity's
/// (`io::spawn::on_kill`), under one record opened here (as `io::tank_vector`); then the rest of
/// the kill, outside it.
pub fn do_server_destroy(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = this(world, v)?;
    let ent = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
    {
        let _rec = crate::probe::open("RespawnableLootFridge.DoServerDestroy", true, false, || None, |s| s.ent = ent);
        super::fridge::cancel_countdown(world, e);
        crate::io::spawn::on_kill(world, e);
    }
    // gotcha: the trace resolves callee ents at flush; after the kill they'd read None
    crate::probe::trace::flush(world);
    crate::entity::kill::kill(world, e);
    Ok(crate::vector::ret_json(world, None))
}

fn read(w: &World, e: Entity, f: fn(&Fridge) -> V) -> Option<V> {
    settings(w, e).map(|_| f(&state(w, e)))
}

fn constant(w: &World, e: Entity, f: fn(&Settings) -> V) -> Option<V> {
    settings(w, e).map(|s| f(&s))
}

fn f32_of(v: &Value) -> Result<f32, String> {
    rsf_vectors::format::f32_of(v).ok_or_else(|| format!("not a float: {v}"))
}

/// A countdown field set: a running countdown re-arms with it.
fn set_countdown(w: &mut World, e: Entity, f: impl FnOnce(&mut Fridge)) {
    update(w, e, f);
    if super::refresh::running(w, e).is_some() {
        rearm(w, e);
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "refreshesUntilFullSpawn",
        read: |w, e| read(w, e, |f| V::Int(f.refreshes_until_full.into())),
        set: Some(|w, e, v| {
            let n = v.as_i64().ok_or("not an int")? as i32;
            update(w, e, |f| f.refreshes_until_full = n);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "openedSinceFullSpawn",
        read: |w, e| read(w, e, |f| V::Bool(f.opened_since_full)),
        set: Some(|w, e, v| {
            let b = v.as_bool().ok_or("not a bool")?;
            update(w, e, |f| f.opened_since_full = b);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "FirstLooterId",
        read: |w, e| read(w, e, |f| V::Int(f.first_looter as i64)),
        set: Some(|w, e, v| {
            let id = v.as_u64().ok_or("not a userid")?;
            update(w, e, |f| f.first_looter = id);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "minSecondsBetweenRefresh",
        read: |w, e| read(w, e, |f| V::F32(f.min)),
        set: Some(|w, e, v| {
            let x = f32_of(v)?;
            update(w, e, |f| f.min = x);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "maxSecondsBetweenRefresh",
        read: |w, e| read(w, e, |f| V::F32(f.max)),
        set: Some(|w, e, v| {
            let x = f32_of(v)?;
            update(w, e, |f| f.max = x);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "timeAtLootCountdownStarted",
        read: |w, e| read(w, e, |f| V::F32(f.started)),
        set: Some(|w, e, v| {
            let x = f32_of(v)?;
            set_countdown(w, e, |f| f.started = x);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "currentLootCountdownLength",
        read: |w, e| read(w, e, |f| V::F32(f.length)),
        set: Some(|w, e, v| {
            let x = f32_of(v)?;
            set_countdown(w, e, |f| f.length = x);
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "isLootCountdownRunning",
        read: |w, e| settings(w, e).map(|_| V::Bool(super::refresh::running(w, e).is_some())),
        set: Some(|w, e, v| {
            match v.as_bool().ok_or("not a bool")? {
                true => rearm(w, e),
                false => super::fridge::cancel_countdown(w, e),
            }
            Ok(())
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "isRestoringFromSave",
        read: |w, e| settings(w, e).map(|_| V::Bool(w.contains_resource::<crate::stability::LoadingSave>())),
        // ours keeps no per-fridge flag: PreServerLoad, the only writer of true, runs under isLoadingSave
        set: Some(|w, _, v| {
            match v.as_bool().ok_or("not a bool")? {
                true => w.insert_resource(crate::stability::LoadingSave),
                false => _ = w.remove_resource::<crate::stability::LoadingSave>(),
            }
            Ok(())
        }),
    }
}

/// Fridge's `OnlyAcceptCategory` (an `ItemCategory`, prefab constant).
fn only_accept_category(w: &World, e: Entity) -> Option<V> {
    settings(w, e)?;
    let name = crate::deployable::ctx::prefab(w, e)?.io.as_ref()?.get("OnlyAcceptCategory")?.as_str()?.to_owned();
    crate::io::industrial::conveyor_filter::CATEGORIES.iter().position(|c| *c == name).map(|i| V::Int(i as i64))
}

inventory::submit! {
    crate::watch::Field { path: "OnlyAcceptCategory", read: only_accept_category, set: None }
}

/// ContainerIOEntity's prefab constants, as its inventory holds them.
fn inventory_const(w: &World, e: Entity, f: fn(&crate::item::ItemContainer) -> i32) -> Option<V> {
    settings(w, e)?;
    w.get::<super::LootInventory>(e).map(|c| V::Int(f(&c.0).into()))
}

inventory::submit! {
    crate::watch::Field { path: "numSlots", read: |w, e| inventory_const(w, e, |c| c.capacity), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "allowedContents", read: |w, e| inventory_const(w, e, |c| c.allowed_contents), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "refreshesForFullRefresh", read: |w, e| constant(w, e, |s| V::Int(s.refreshes_for_full.into())), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "initialLootSpawn", read: |w, e| constant(w, e, |s| V::Bool(s.initial)), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "blockPlayerItemInput", read: |w, e| constant(w, e, |s| V::Bool(s.block_input)), set: None }
}

inventory::submit! {
    crate::watch::Field { path: "requiresPowerToOpen", read: |w, e| constant(w, e, |s| V::Bool(s.requires_power)), set: None }
}
