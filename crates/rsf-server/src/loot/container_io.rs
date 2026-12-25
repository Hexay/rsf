//! Inventories of entities that are no `StorageContainer` (`truth::container_io`): created at
//! `ServerInit` (or loaded from the save's `storageBox`) and looted through `RPC_OpenLoot`.
//! Not ported: subclass behaviour around the panel (a `BiofuelGenerator`'s processing update;
//! FogMachine's fuel flag: `io::fog`); the types `truth::container_io` leaves out.

use bevy_ecs::prelude::*;

use super::LootInventory;
use super::panel;
use crate::base::flags::{self, OPEN};
use crate::base::storage::{CONTAINER_LOCKED, LOCKED_MESSAGE};
use crate::entity::saved::Disk;
use crate::entity::{NetIds, Networkable};
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::truth::container_io::{ContainerIoFields, IoKind};
use crate::truth::{ItemDefinitions, Prefabs};

pub fn fields(world: &World, e: Entity) -> Option<ContainerIoFields> {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.base.container_io.clone())
}

/// `CreateInventory`; uid 0 is `giveUID: false`.
fn create_inventory(world: &World, f: &ContainerIoFields, uid: u64) -> ItemContainer {
    let mut c = ItemContainer::server_initialize(uid, f.num_slots, 0, 0, Accept::Any);
    c.allowed_contents = f.allowed_contents;
    c.max_stack_size = f.max_stack_size;
    c.allowed_items = f.allowed_items.iter().filter_map(|n| world.resource::<ItemDefinitions>().by_name(n).map(|d| d.itemid)).collect();
    c
}

/// port: ItemBasedFlowRestrictor.PreServerLoad — `CreateInventory(giveUID: false)`: `Load` gives it the saved uid.
#[crate::probe::hit]
fn flow_restrictor_pre_server_load(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    let c = create_inventory(world, &f, 0);
    world.entity_mut(e).insert(LootInventory(c));
}

/// port: ContainerIOEntity.ServerInit → CreateInventory (+ Load's `storageBox` at `numSlots`, its
/// saved allowedContents, allowed items and maxStackSize over CreateInventory's: a crude tank's 2000;
/// `LiquidContainer.ServerInit`'s `startingAmount`), ItemBasedFlowRestrictor /
/// PowergridFuseBox / IndustrialCrafter the same.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else { return };
    if world.get::<LootInventory>(e).is_some() {
        return;
    }
    let disk = world.entity_mut(e).take::<Disk>();
    if disk.is_some() && crate::deployable::ctx::is(world, e, "ItemBasedFlowRestrictor") {
        flow_restrictor_pre_server_load(world, e);
    }
    let saved = disk
        .as_ref()
        .and_then(|d| d.0.storage_box.as_deref())
        .and_then(|b| b.contents.as_deref())
        .cloned();
    let mut c = match saved {
        Some(p) => {
            let mut c = crate::persist::rehydrate::container(world, &p, Accept::Any);
            if c.uid == 0 {
                c.uid = world.resource_mut::<NetIds>().take().0;
            }
            c.capacity = f.num_slots;
            c
        }
        None => {
            let uid = world.resource_mut::<NetIds>().take().0;
            create_inventory(world, &f, uid)
        }
    };
    let defs = world.resource::<ItemDefinitions>();
    c.whitelist = f.accept_only.iter().filter_map(|n| defs.by_name(n).map(|d| d.itemid)).collect();
    let liquid = f
        .starting_liquid
        .as_ref()
        .filter(|_| disk.is_none())
        .and_then(|(l, amount)| Some((defs.by_name(l)?.itemid, *amount)));
    if let Some((itemid, amount)) = liquid
        && let Some(item) = crate::item_create::create(world, itemid, amount)
    {
        let _ = super::move_to_gated(world, e, &mut c, item);
    }
    world.entity_mut(e).insert(LootInventory(c));
    if let Some(d) = &disk {
        super::fridge_disk::load(world, e, &d.0);
    }
}

/// port: ContainerIOEntity.RPC_OpenLoot (guard IsVisible(3)) → PlayerOpenLoot(lootPanelName);
/// ItemBasedFlowRestrictor / PowergridFuseBox.RPC_OpenLoot. `false`: `target` has none.
#[crate::probe::hit]
pub fn rpc_open_loot(world: &mut World, player: Entity, target: Entity) -> bool {
    let lift = crate::deployable::car_lift::loot::is_lift(world, target);
    let Some(f) = fields(world, target).filter(|f| lift || !f.own_loot) else { return false };
    if !crate::rpc_surface::guards::test(world, player, target, panel::RPC_OPEN_LOOT, crate::rpc_surface::Guard::IsVisible(3.0))
        || world.get::<LootInventory>(target).is_none()
        || !super::pickup::can_interact(world, player)
    {
        return true;
    }
    if lift {
        crate::deployable::car_lift::loot::player_open_loot(world, player, target);
        return true;
    }
    crate::io::biofuel::player_open_loot(world, target);
    open(world, player, target, &f);
    true
}

/// port: ContainerIOEntity.PlayerOpenLoot — `false`: a gate refused.
#[crate::probe::port(this = target)]
pub fn player_open_loot(world: &mut World, player: Entity, target: Entity) -> bool {
    world.get::<LootInventory>(target).is_some() && fields(world, target).is_some_and(|f| open(world, player, target, &f))
}

fn open(world: &mut World, player: Entity, target: Entity, f: &ContainerIoFields) -> bool {
    if f.kind == IoKind::ContainerIo
        && (crate::plugins::hooks::can_loot_entity(world, player, target) || !can_open(world, player, target))
    {
        return false;
    }
    panel::clear(world, player);
    super::fridge::on_start_being_looted(world, target, player);
    panel::start_looting(world, player, target);
    panel::set_open(world, target, true);
    super::player_loot::add_container(world, player, super::player_loot::LootRef::Inventory(target));
    panel::send_update(world, player);
    panel::open_panel(world, player, &f.loot_panel_name);
    true
}

/// port: ContainerIOEntity.CanOpenLootPanel — `CanBeLooted`, then a lock's `OnTryToOpen` (Error toast).
#[crate::probe::port(this = e)]
fn can_open_loot_panel(world: &mut World, player: Entity, e: Entity) -> bool {
    if !super::fridge::can_be_looted(world, e) {
        return false;
    }
    if !crate::base::lock::entity_can_open(world, e, player) {
        crate::base::toast(world, player, 5, CONTAINER_LOCKED);
        return false;
    }
    true
}

/// `ContainerIOEntity.PlayerOpenLoot`'s gates: `needsBuildingPrivilegeToUse` needs `CanBuild` (silent;
/// `requireAuthIfNotLocked` is off with `canRequireAuthIfNoLock`), `onlyOneUser` while open or `IsTransferring`
/// (Red_Normal "storage.locked"), `CanOpenLootPanel`.
fn can_open(world: &mut World, player: Entity, e: Entity) -> bool {
    let Some(base) = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map(|p| p.fields.base.clone())
    else {
        return false;
    };
    if base.needs_building_privilege_to_use && !crate::privilege::lookup::can_build(world, player) {
        return false;
    }
    if base.only_one_user && flags::has(world, e, OPEN) || crate::entity::flags_port::is_transferring(world, e) {
        crate::base::toast(world, player, 1, LOCKED_MESSAGE);
        return false;
    }
    if !can_open_loot_panel(world, player, e) {
        return false;
    }
    // port: AutoTurret.OnStartBeingLooted (PlayerLoot.StartLootingEntity, past its Clear): authed players only
    if crate::deployable::ctx::is(world, e, "AutoTurret") && !crate::io::turret::is_authed(world, e, crate::deployable::ctx::userid(world, player)) {
        panel::clear(world, player);
        return false;
    }
    // PlayerLoot.StartLootingEntity
    !crate::deployable::ctx::is(world, e, "ModularCarGarage") || crate::deployable::car_lift::loot::can_be_looted(world, e)
}

/// The `SendNetworkUpdate` of `PowergridFuseBox.OnItemAddedOrRemoved` (its message shows the fuses).
// TODO(exact): `OnItemPositionChanged` sends one too.
pub fn on_fuse_added_or_removed(world: &mut World, e: Entity) {
    if crate::deployable::ctx::is(world, e, "PowergridFuseBox") {
        world.entity_mut(e).insert(crate::entity::NetworkDirty);
    }
}

/// `PlayerStoppedLooting` of the fuse boxes is empty: `Open` stays set.
pub fn keeps_open(world: &World, e: Entity) -> bool {
    fields(world, e).is_some_and(|f| f.kind == IoKind::FuseBox)
}
