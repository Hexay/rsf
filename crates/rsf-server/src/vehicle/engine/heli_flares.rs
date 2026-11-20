//! `HelicopterFlares` (the flare storage of the minicopter, scrap heli and attack heli:
//! `PlayerHelicopterWithFlares.flareStoragePrefab`) and its owner's `flaresInstance`. Firing
//! (`TryFireFlare`, `LaunchFlare`, `HeliPilotFlare`) is not ported.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, HelicopterFlares as ProtoFlares};

use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::entity::sync_vars::{self, NetOnly};
use crate::loot::LootInventory;
use crate::loot::add_item::{LimitStack, add_item};

/// `PlayerHelicopterWithFlares.flaresInstance` (the storage's net id).
#[derive(Component, Debug, Clone, Copy)]
pub struct FlaresInstance(pub u64);

/// `HelicopterFlares.HasFlares` (sync var 0, network only).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HasFlares(pub bool);

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "__sync_HasFlares",
        read: |w, e| w.get::<HasFlares>(e).map(|h| crate::probe::V::Bool(h.0)),
        set: Some(|w, e, v| {
            let has = v.as_bool().ok_or("not a bool")?;
            w.entity_mut(e).insert((HasFlares(has), NetOnly(vec![u8::from(has)])));
            Ok(())
        }),
    }
}

fn is(world: &World, e: Entity, class: &str) -> bool {
    crate::vehicle::prefab(world, e).is_some_and(|p| p.is(class))
}

fn flare_item(world: &World, storage: Entity) -> Option<i32> {
    let name = crate::vehicle::prefab(world, storage)?.fields.base.storage_allowed_items.first()?.clone();
    Some(world.resource::<crate::truth::ItemDefinitions>().by_name(&name)?.itemid)
}

/// The storage's item uids as last seen: `OnItemAddedOrRemoved` fires when one comes or goes, not
/// when a stack's amount changes.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
struct Seen(Vec<u64>);

fn signature(world: &World, storage: Entity) -> Seen {
    Seen(world.get::<LootInventory>(storage).map_or_else(Vec::new, |l| l.0.items.iter().map(|i| i.uid).collect()))
}

/// A flare storage's `ServerInit`: its owner's `OnChildAdded`, then `Load`.
pub fn server_init(world: &mut World, storage: Entity) {
    if !is(world, storage, "HelicopterFlares") {
        return;
    }
    if let Some(heli) = crate::children::parent_of(world, storage) {
        on_child_added(world, heli, storage);
    }
    load(world, storage);
}

/// port: PlayerHelicopterWithFlares.OnChildAdded — a flare storage child becomes `flaresInstance`.
#[crate::probe::hit]
pub fn on_child_added(world: &mut World, heli: Entity, child: Entity) {
    if !is(world, heli, "PlayerHelicopterWithFlares") || !is(world, child, "HelicopterFlares") {
        return;
    }
    if let Some(id) = world.get::<Networkable>(child).map(|n| n.id.0) {
        world.entity_mut(heli).insert(FlaresInstance(id));
    }
}

/// port: HelicopterFlares.Load — `HasFlares` from the restored items.
#[crate::probe::hit]
pub fn load(world: &mut World, storage: Entity) {
    let has = find_flare_ammo(world, storage);
    let seen = signature(world, storage);
    world.entity_mut(storage).insert((HasFlares(has), NetOnly(vec![u8::from(has)]), seen));
}

/// port: HelicopterFlares.FindFlareAmmo
#[crate::probe::hit]
pub fn find_flare_ammo(world: &World, storage: Entity) -> bool {
    let (Some(id), Some(inv)) = (flare_item(world, storage), world.get::<LootInventory>(storage)) else { return false };
    inv.0.items.iter().any(|i| i.itemid == id)
}

/// The `HasFlares` setter: queues the sync var when it changes.
fn set_has_flares(world: &mut World, storage: Entity, has: bool) {
    if world.get::<HasFlares>(storage).is_some_and(|h| h.0 == has) {
        return;
    }
    world.entity_mut(storage).insert((HasFlares(has), NetOnly(vec![u8::from(has)])));
    sync_vars::queue(world, storage, 0, |b| (!b.is_empty()).then(|| std::iter::once(0..1).collect()));
}

/// port: HelicopterFlares.OnItemAddedOrRemoved
#[crate::probe::hit]
pub fn on_item_added_or_removed(world: &mut World, storage: Entity) {
    let has = find_flare_ammo(world, storage);
    set_has_flares(world, storage, has);
}

/// [`on_item_added_or_removed`] for each storage whose items changed since last seen, in net id
/// order (a poll each frame, as `engine::storage::poll`).
pub fn poll(world: &mut World) {
    let mut due: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &Seen), (), _>(world, |q, w| q.iter(w).map(|(e, n, _)| (n.id.0, e)).collect());
    due.sort_unstable();
    for (_, e) in due {
        notice_changes(world, e);
    }
}

fn notice_changes(world: &mut World, storage: Entity) {
    let seen = signature(world, storage);
    if world.get::<Seen>(storage).is_some_and(|s| *s == seen) {
        return;
    }
    world.entity_mut(storage).insert(seen);
    on_item_added_or_removed(world, storage);
}

/// port: HelicopterFlares.RefillFlares — two stacks of flares into the one slot (the second is
/// removed, its uid taken).
#[crate::probe::hit]
pub fn refill_flares(world: &mut World, storage: Entity) {
    let Some(id) = world.resource::<crate::truth::ItemDefinitions>().by_name("flare").map(|d| (d.itemid, d.stackable)) else { return };
    let Some(mut c) = world.get::<LootInventory>(storage).map(|l| l.0.clone()) else { return };
    add_item(world, Some(storage), &mut c, id.0, id.1 * 2, LimitStack::All);
    world.entity_mut(storage).insert(LootInventory(c));
    notice_changes(world, storage);
}

/// port: VehicleSpawnPoint.AddStartingFlares
#[crate::probe::hit]
pub fn add_starting_flares(world: &mut World, vehicle: Entity) {
    if let Some(s) = get_flares(world, vehicle) {
        refill_flares(world, s);
    }
}

/// port: PlayerHelicopterWithFlares.GetFlares
#[crate::probe::hit]
pub fn get_flares(world: &World, heli: Entity) -> Option<Entity> {
    crate::farming::entity_of(world, instance(world, heli)?)
}

/// `flaresInstance.uid`: set by OnChildAdded, else the flare child itself (a fresh heli's template
/// child runs ServerInit before its parent link), else the restored save's.
fn instance(world: &World, heli: Entity) -> Option<u64> {
    if let Some(f) = world.get::<FlaresInstance>(heli) {
        return Some(f.0);
    }
    // try_query is None until some HasFlares exists: that must still reach the Restored fallback
    let child = world.try_query::<(Entity, &Networkable, &HasFlares)>().and_then(|mut q| {
        q.iter(world).find(|(e, _, _)| crate::children::parent_of(world, *e) == Some(heli)).map(|(_, n, _)| n.id.0)
    });
    child.or_else(|| world.get::<crate::entity::saved::Restored>(heli).and_then(|r| r.0.helicopter_flares.as_deref()).map(|f| f.flare_storage_id.0))
}

/// port: HelicopterFlares.CanBeLooted — not while the owner is on; `true` for anything else.
#[crate::probe::hit]
pub fn can_be_looted(world: &World, storage: Entity) -> bool {
    if world.get::<HasFlares>(storage).is_none() {
        return true;
    }
    crate::children::parent_of(world, storage).is_none_or(|heli| !crate::base::flags::has(world, heli, crate::base::flags::ON))
}

/// port: PlayerHelicopterWithFlares.Save — `helicopterFlares.flareStorageID`.
#[crate::probe::hit]
pub fn save(world: &World, heli: Entity, msg: &mut ProtoEntity) {
    if !is(world, heli, "PlayerHelicopterWithFlares") {
        return;
    }
    let uid = instance(world, heli).unwrap_or(0);
    msg.helicopter_flares = Some(Box::new(ProtoFlares { flare_storage_id: NetworkableId(uid) }));
}
