//! `BaseProjectile.primaryMagazine` on a gun's held entity: created at `ServerInit`, networked to
//! the owner only (`BaseProjectile.Save`), mirrored into the item's `ammoCount` (`Item.Save`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{
    BaseProjectile as ProtoProjectile, Entity as ProtoEntity, Magazine as ProtoMagazine,
};

use crate::entity::held::{Held, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::save::SaveInfo;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::truth::projectile::{AmmoDef, WeaponFields};
use crate::truth::{ItemDefinitions, Prefabs};

/// `BaseProjectile.Magazine`'s runtime state; `ammo_type` 0 is none.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Magazine {
    pub capacity: i32,
    pub contents: i32,
    pub ammo_type: i32,
    /// `definition.ammoTypes`.
    pub ammo_types: i32,
}

/// The gun's `BaseProjectile` fields.
pub fn weapon_fields(world: &World, weapon: Entity) -> Option<WeaponFields> {
    let id = world.get::<Networkable>(weapon)?.prefab_id;
    world
        .resource::<Prefabs>()
        .get(id)?
        .fields
        .projectile
        .clone()
}

/// The magazine's ammo item's `ItemModProjectile` (`PrimaryMagazineAmmo`).
pub fn ammo_def(world: &World, itemid: i32) -> Option<AmmoDef> {
    world
        .resource::<ItemDefinitions>()
        .get(itemid)?
        .ammo
        .as_deref()
        .cloned()
}

/// port: BaseProjectile.ServerInit's `Invoke(DelayedModSetup, 0.1)` (after [`server_init`]'s
/// magazine). TODO(exact): DelayedModSetup's ModsChanged hookup is cadence only.
#[crate::probe::hit]
pub fn invoke_delayed_mod_setup(world: &mut World, weapon: Entity) {
    if is_projectile(world, weapon) && crate::determinism::lockstep_on(world) {
        crate::entity::invoke_handler::invoke_randomized(world, weapon, "BaseProjectile.DelayedModSetup", 0.1, -1.0, 0.0);
    }
}

/// port: BaseProjectile.ModsChanged — `Invoke(DelayedModsChanged, 0.1)` once DelayedModSetup has
/// hooked the gun's contents (its invoke no longer pending). TODO(exact): DelayedModsChanged's
/// magazine resize is cadence only; only `npc::weapon::add_mod` calls this, not every contents move.
#[crate::probe::hit]
pub fn mods_changed(world: &mut World, weapon: Entity) {
    use crate::entity::invoke_handler::{invoke_randomized, is_invoking};
    if is_projectile(world, weapon) && crate::determinism::lockstep_on(world) && !is_invoking(world, weapon, "BaseProjectile.DelayedModSetup") {
        invoke_randomized(world, weapon, "BaseProjectile.DelayedModsChanged", 0.1, -1.0, 0.0);
    }
}

fn is_projectile(world: &World, weapon: Entity) -> bool {
    world.get::<Networkable>(weapon).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("BaseProjectile"))
}

/// port: BaseProjectile.ServerInit → Magazine.ServerInit — a built-in size sets the capacity; the
/// prefab's contents and ammo type stay.
#[crate::probe::hit]
pub fn server_init(world: &mut World, weapon: Entity) {
    let Some(f) = weapon_fields(world, weapon) else {
        return;
    };
    let m = &f.magazine;
    let ammo_type = m
        .ammo_type
        .as_deref()
        .and_then(|s| world.resource::<ItemDefinitions>().by_name(s))
        .map_or(0, |d| d.itemid);
    let capacity = if m.built_in_size > 0 {
        m.built_in_size
    } else {
        m.capacity
    };
    world.entity_mut(weapon).insert((
        Magazine {
            capacity,
            contents: m.contents,
            ammo_type,
            ammo_types: m.ammo_types,
        },
        super::reload::ReloadState::default(),
    ));
}

/// port: Item.Save's `ammoCount` — `contents + 1` for a gun's held entity, a chainsaw's or
/// flamethrower's `ammo + 1`, 0 otherwise.
#[crate::probe::hit]
pub fn item_ammo_count(world: &World, held: u64) -> i32 {
    let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(held)) else {
        return 0;
    };
    world
        .get::<Magazine>(e)
        .map(|m| m.contents)
        .or_else(|| crate::weapons::chainsaw::ammo(world, e))
        .or_else(|| crate::weapons::flamethrower::ammo(world, e))
        .map_or(0, |n| n + 1)
}

/// port: BaseProjectile.SetAmmoCount — `contents = n`, `InvalidateNetworkCache`, then
/// `GetItem().MarkDirty()` (the container's next `UpdatedItemContainer` carries the new `ammoCount`).
#[crate::probe::hit]
pub fn set_ammo_count(world: &mut World, weapon: Entity, n: i32) {
    if let Some(mut m) = world.get_mut::<Magazine>(weapon) {
        m.contents = n;
    }
    crate::entity::net_cache::invalidate(world, weapon);
    let (Some(owner), Some(uid)) = (
        owner_player(world, weapon),
        world.get::<Held>(weapon).map(|h| h.item_uid),
    ) else {
        return;
    };
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(owner) {
        if let Some((c, i)) = inv.containers.find(uid) {
            inv.containers.0[c].items[i].ammo_count = n + 1;
            inv.containers.0[c].dirty = true;
        }
    // a turret's gun: `owner` is the turret, its item in the turret's storage
    } else if let Some(mut c) = world.get_mut::<crate::loot::LootInventory>(owner)
        && let Some(i) = c.0.find(uid)
    {
        c.0.items[i].ammo_count = n + 1;
        c.0.dirty = true;
    }
}

/// port: BaseProjectile.ModifyAmmoCount
#[crate::probe::hit]
pub fn modify_ammo_count(world: &mut World, weapon: Entity, delta: i32) {
    let n = world.get::<Magazine>(weapon).map_or(0, |m| m.contents);
    set_ammo_count(world, weapon, n + delta);
}

/// port: ArrowWeapon.ForceSendMagazine — bows, crossbows and
/// launchers send their magazine to everyone (the base override is spectators only).
/// port: BaseLauncher.ForceSendMagazine
#[crate::probe::hit]
fn force_send(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("ArrowWeapon") || p.is("BaseLauncher"))
}

/// port: BaseProjectile.Save (network) + Magazine.Save — the magazine to the owner (or
/// `force_send`; spectators are not modelled); an ammo-less magazine saves contents and ammo
/// type 0.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(m) = world.get::<Magazine>(e) else {
        return;
    };
    let to_owner = owner_player(world, e)
        .and_then(|p| world.get::<Player>(p))
        .and_then(|p| p.owner)
        == Some(info.for_connection)
        || force_send(world, e);
    let loaded = m.ammo_type != 0;
    msg.base_projectile = Some(Box::new(ProtoProjectile {
        primary_magazine: to_owner.then(|| {
            Box::new(ProtoMagazine {
                capacity: m.capacity,
                contents: if loaded { m.contents } else { 0 },
                ammo_type: m.ammo_type,
            })
        }),
    }));
}
