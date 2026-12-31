//! `Catapult`: reload (`reload`), fire (`fire`), the loaded ammo (`CatapultAmmoContainer`'s
//! `OnItemAddedOrRemoved` → `UpdateLoadedAmmo`, polled per frame), its Rigidbody (`on_body`).

pub mod arm;
pub mod fire;
#[cfg(feature = "physx")]
pub mod on_body;
pub mod reload;

use bevy_ecs::prelude::*;

use crate::base::flags::{self, UNUSED23};
use crate::entity::net_cached::with_query;
use crate::entity::saved::Restored;
use crate::loot::LootInventory;
use crate::rpc_surface::{Guard, guards::test};
use crate::sim::SimTime;
use crate::truth::StringPool;

pub use reload::Reloader;

/// A catapult's server state beyond its save record.
#[derive(Component, Debug, Clone, Default)]
pub struct Catapult {
    /// `ammoStorageRef`, found on the first poll.
    storage: Option<Entity>,
    /// The storage's item uids as last polled.
    seen: Option<Vec<u64>>,
    /// `loadedAmmoItem` (uid): `Load` restores only the def.
    loaded_item: Option<u64>,
    /// `loadedAmmoDef` (itemid).
    loaded_def: Option<i32>,
    /// `timeSinceLastFire`'s start.
    last_fire: Option<f32>,
    /// `FireAnimation`'s `Invoke(…, 0.5)`: `reloadProgress = 0`.
    zero_at: Option<f32>,
    /// `AdminReload`'s `Invoke(StopPlayerReload, 0.5)`.
    stop_reload_at: Option<f32>,
    /// `InitShared`'s `Invoke(…, 0.25)`: the Animator gets the loaded progress.
    animate_at: Option<f32>,
    /// The Animator's "Reload".
    animated: f32,
}

pub fn is_catapult(world: &World, e: Entity) -> bool {
    super::prefab(world, e).is_some_and(|p| p.is("Catapult"))
}

/// A catapult's state; a loaded one's `loadedAmmoDef` from its save (`Catapult.Load`).
pub fn server_init(world: &mut World, e: Entity) {
    if !is_catapult(world, e) {
        return;
    }
    let def = world.get::<Restored>(e).and_then(|r| r.0.catapult.as_ref()).map_or(0, |c| c.ammo_type);
    let animate_at = Some(world.resource::<SimTime>().seconds() + 0.25);
    world.entity_mut(e).insert(Catapult { loaded_def: (def != 0).then_some(def), animate_at, ..Default::default() });
    // Colliders of a loading save were made before the `Prefabs` resource, so without `arm::parts`.
    crate::entity::colliders::move_colliders(world, e);
    // Save writes the type only with a `loadedAmmoItem`, which Load never restores.
    if let Some(c) = world.get_mut::<Restored>(e).and_then(|r| r.into_inner().0.catapult.as_mut()) {
        c.ammo_type = 0;
    }
}

/// The catapult's `reloadProgress` (its save's `catapult.reloadProgress`).
pub fn reload_progress(world: &World, e: Entity) -> f32 {
    world.get::<Restored>(e).and_then(|r| r.0.catapult.as_ref()).map_or(0.0, |c| c.reload_progress)
}

pub fn set_reload_progress(world: &mut World, e: Entity, v: f32) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.catapult.get_or_insert_with(Default::default).reload_progress = v;
    }
}

/// `reloadProgress = v; animator.SetFloat("Reload", v)`.
fn set_animated_progress(world: &mut World, e: Entity, v: f32) {
    set_reload_progress(world, e, v);
    animate(world, e);
}

/// `animator.SetFloat("Reload", reloadProgress)`
fn animate(world: &mut World, e: Entity) {
    let v = reload_progress(world, e);
    let Some(mut c) = world.get_mut::<Catapult>(e) else { return };
    if std::mem::replace(&mut c.animated, v) != v {
        turn_arm(world, e);
    }
}

fn turn_arm(world: &mut World, e: Entity) {
    crate::entity::colliders::move_colliders(world, e);
    #[cfg(feature = "physx")]
    on_body::arm_moved(world, e);
}

/// `timeSinceLastFire`: since the server started (`TimeSince` 0) until the first shot.
pub fn since_last_fire(world: &World, e: Entity) -> f32 {
    let now = crate::determinism::start::time(world);
    now - world.get::<Catapult>(e).and_then(|c| c.last_fire).unwrap_or(0.0)
}

fn storage(world: &mut World, e: Entity) -> Option<Entity> {
    if let Some(s) = world.get::<Catapult>(e).and_then(|c| c.storage).filter(|&s| world.get_entity(s).is_ok()) {
        return Some(s);
    }
    let info = super::prefab(world, e)?.clone();
    let s = super::loot::child_storage(world, &info, e, "ammoStoragePrefab")?;
    world.get_mut::<Catapult>(e)?.storage = Some(s);
    Some(s)
}

/// The catapult RPCs; `false` when `name` is none of them or the target is no catapult.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, name: u32) -> bool {
    let pool = world.resource::<StringPool>();
    let [start, cancel, fire] = ["SERVER_ReloadStart", "SERVER_CancelReload", "SERVER_WantsFire"].map(|n| pool.get(n));
    if ![start, cancel, fire].contains(&name) || !is_catapult(world, target) {
        return false;
    }
    let near = test(world, player, target, name, Guard::distance(3.0));
    if name == fire {
        if near {
            fire::wants_fire(world, player, target);
        }
    } else if !near || !test(world, player, target, name, Guard::IsVisible(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "siege RPC: attribute guard");
    } else if name == start {
        reload::reload_start(world, player, target);
    } else if world.get::<Reloader>(target).is_some_and(|r| r.player == player) {
        reload::stop_reload(world, target);
    }
    true
}

/// port: CatapultAmmoContainer.OnItemAddedOrRemoved → Catapult.UpdateLoadedAmmo — per changed
/// item: added, it is the loaded ammo; removed, nothing is (`Unused23` local, then an immediate
/// update). The first poll takes the storage as it is.
#[crate::probe::hit]
fn poll_ammo(world: &mut World, e: Entity) {
    let Some(s) = storage(world, e) else { return };
    let uids: Vec<(u64, i32)> = world.get::<LootInventory>(s).map(|c| c.0.items.iter().map(|i| (i.uid, i.itemid)).collect()).unwrap_or_default();
    let Some(mut c) = world.get::<Catapult>(e).cloned() else { return };
    let Some(seen) = c.seen.replace(uids.iter().map(|u| u.0).collect()) else {
        world.entity_mut(e).insert(c);
        return;
    };
    let removed = seen.iter().any(|u| !uids.iter().any(|n| n.0 == *u));
    let added = uids.iter().rev().find(|n| !seen.contains(&n.0)).copied();
    if !removed && added.is_none() {
        return;
    }
    (c.loaded_item, c.loaded_def) = added.map_or((None, None), |(u, d)| (Some(u), Some(d)));
    let ammo_type = c.loaded_item.and(c.loaded_def).unwrap_or(0);
    world.entity_mut(e).insert(c);
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.catapult.get_or_insert_with(Default::default).ammo_type = ammo_type;
    }
    flags::set_local(world, e, UNUSED23, added.is_some());
    crate::entity::network::send_network_update_immediate(world, e);
}

/// Per frame: the ammo poll, the `ReloadProgress` invoke, `FireAnimation`'s and `AdminReload`'s
/// one-shot invokes.
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let cats: Vec<Entity> = with_query::<Entity, With<Catapult>, _>(world, |q, w| q.iter(w).collect());
    for e in cats {
        poll_ammo(world, e);
        reload::tick(world, e, now);
        let Some(mut c) = world.get::<Catapult>(e).cloned() else { continue };
        let zero = c.zero_at.take_if(|t| *t <= now).is_some();
        let stop = c.stop_reload_at.take_if(|t| *t <= now).is_some();
        let init = c.animate_at.take_if(|t| *t <= now).is_some();
        world.entity_mut(e).insert(c);
        if init {
            animate(world, e);
        }
        if zero {
            set_animated_progress(world, e, 0.0);
        }
        if stop {
            reload::stop_reload(world, e);
        }
    }
}
