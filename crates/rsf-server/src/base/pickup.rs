//! `BaseCombatEntity.RPC_PickupStart` (guard `MaxDistance(3)`): a deployable back into its item,
//! with the type overrides of doors, storage, boxes, ovens and sleeping bags.

use bevy_ecs::prelude::*;

use super::flags::{self, OPEN};
use super::slots;
use crate::combat::hurt::Combat;
use crate::entity::held::Held;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable, kill, rpc};
use crate::gather::give::{GiveReason, create, give_item};
use crate::loot::LootInventory;
use crate::net::Outbox;
use crate::truth::base_fields::PickupFields;
use crate::truth::{ItemDefinitions, PrefabInfo, Prefabs, StringPool};

pub const RPC_PICKUP_START: u32 = 1_191_093_595;
/// `ItemOwnershipPhrases.PickedUp.token`.
pub const OWNERSHIP_PICKED_UP: &str = "ownership.pick_up";
const ITEM_HAS_LOCK: &str = "pickuperrors_itemhaslock";
const ITEM_INVENTORY_MUST_BE_EMPTY: &str = "pickuperror_iteminventorymustbeempty";
const ITEM_HAS_ATTACHMENT: &str = "pickuperrors_itemhasattachment";
const ITEM_IS_ARMED: &str = "pickuperrors_itemisarmed";

fn info(world: &World, e: Entity) -> Option<PrefabInfo> {
    let n = world.get::<Networkable>(e)?;
    world.resource::<Prefabs>().get(n.prefab_id).cloned()
}

/// The active item's held entity is of `type_name` (`IsHoldingEntity<T>`).
pub fn holding(world: &World, player: Entity, type_name: &str) -> bool {
    let Some(item) = world.get::<PlayerInventory>(player).and_then(|i| i.active()) else {
        return false;
    };
    world
        .resource::<NetIndex>()
        .0
        .get(&NetId(item.held_entity))
        .filter(|&&h| world.get::<Held>(h).is_some())
        .and_then(|&h| info(world, h))
        .is_some_and(|p| p.is(type_name))
}

/// `true` when `target` takes the RPC (a combat entity with pickup data).
pub fn on_rpc(world: &mut World, player: Entity, target: Entity) -> bool {
    let Some(p) = info(world, target) else {
        return false;
    };
    let Some(pickup) = p.fields.base.pickup.clone().filter(|_| p.is("BaseCombatEntity")) else {
        return false;
    };
    if !crate::rpc_surface::guards::test_named(world, player, target, "RPC_PickupStart", crate::rpc_surface::Guard::distance(3.0)) {
        tracing::debug!(target: "rsf_server::validate", "RPC_PickupStart: MaxDistance(3)");
        return true;
    }
    pickup_start(world, player, target, &p, &pickup);
    true
}

/// port: BaseCombatEntity.ShouldDisplayPickupOption (+ Door / SleepingBag / BaseMountable
/// overrides) — no boats, tutorials or `PickupVolume`s (not baked).
#[crate::probe::hit]
fn should_display(world: &World, player: Entity, e: Entity, p: &PrefabInfo, f: &PickupFields) -> bool {
    if p.is("BaseMountable") && any_mounted(world, e, p) {
        return false;
    }
    let base = f.enabled
        && (!f.require_building_privilege || crate::privilege::lookup::can_build(world, player))
        && (!f.require_hammer || holding(world, player, "Hammer"));
    if p.fields.base.door.is_some() {
        return base && flags::has(world, e, OPEN) && slots::get_lock(world, e).is_none();
    }
    if let Some(bag) = world.get::<super::bag::Bag>(e) {
        let authed = crate::entity::bounds::world_bounds(world, player).is_some_and(|o| {
            crate::privilege::lookup::is_building_authed_at(world, player, &o)
        });
        let me = world.get::<Player>(player).map(|p| p.userid);
        return base && (authed || me == Some(bag.deployer));
    }
    // BearTrap: `CanBuild` even without `requireBuildingPrivilege`.
    if p.is("BearTrap") {
        return base && crate::privilege::lookup::can_build(world, player);
    }
    base
}

/// port: BaseMountable.AnyMounted (`IsBusy`); a vehicle's override: `base_vehicle`.
#[crate::probe::hit]
fn any_mounted(world: &World, e: Entity, p: &PrefabInfo) -> bool {
    if p.is("BaseVehicle") {
        return crate::vehicle::base_vehicle::any_mounted(world, e);
    }
    crate::entity::flags_port::is_busy(world, e)
}

/// port: StorageContainer.CanCompletePickup — the error token, if any.
/// port: BoxStorage.CanCompletePickup
/// port: BaseOven.CanCompletePickup
/// port: BearTrap.CanCompletePickup
#[crate::probe::hit]
fn cannot_complete(world: &mut World, e: Entity, p: &PrefabInfo, f: &PickupFields) -> Option<&'static str> {
    if p.is("BearTrap") && flags::has(world, e, flags::ON) {
        return Some(ITEM_IS_ARMED);
    }
    if !p.is("StorageContainer") {
        return None;
    }
    if slots::get_lock(world, e).is_some() {
        return Some(ITEM_HAS_LOCK);
    }
    let empty = world.get::<LootInventory>(e).is_none_or(|c| c.0.items.is_empty());
    if f.require_empty_inv && !empty {
        return Some(ITEM_INVENTORY_MUST_BE_EMPTY);
    }
    let id = world.get::<Networkable>(e)?.id;
    if (p.is("BoxStorage") || p.is("BaseOven")) && !slots::children_of(world, id).is_empty() {
        return Some(ITEM_HAS_ATTACHMENT);
    }
    None
}

/// port: BaseCombatEntity.RPC_PickupStart — the item (`itemCount`, skin, the entity's `ItemOwnership`
/// or `ownership.pick_up`, condition from health), a sign's `OnPickedUpPreItemMove`, `GiveItem(PickedUp)`,
/// `OnPickedUp` (storage hands its items over), `Kill()`.
#[crate::probe::hit]
fn pickup_start(world: &mut World, player: Entity, e: Entity, p: &PrefabInfo, f: &PickupFields) {
    if !crate::loot::pickup::can_interact(world, player) || !should_display(world, player, e, p, f) {
        return;
    }
    if let Some(token) = cannot_complete(world, e, p, f) {
        let target = f.item_target.clone().unwrap_or_default();
        return error_toast(world, player, e, token, &target);
    }
    // No error reason given: vanilla only logs a warning.
    if crate::plugins::action_hooks::can_pickup_entity(world, player, e) == Some(false) {
        return;
    }
    let Some(itemid) = f
        .item_target
        .as_deref()
        .and_then(|n| world.resource::<ItemDefinitions>().by_name(n).map(|d| d.itemid))
    else {
        return;
    };
    let Some(mut item) = create(world, itemid, f.item_count) else {
        return;
    };
    item.skin = world.get::<crate::building::Placed>(e).map_or(0, |pl| pl.skin);
    match world.get::<Restored>(e).and_then(|r| r.0.ownership.clone()) {
        Some(o) if o.reason.as_deref().is_some_and(|r| !r.is_empty()) => {
            item.set_ownership_share(&crate::item::Ownership { username: o.username, reason: o.reason, amount: o.amount });
        }
        _ => crate::item_create::set_ownership_by(world, &mut item, player, OWNERSHIP_PICKED_UP),
    }
    if f.set_condition_from_health
        && let Some((c, max)) = item.condition.as_mut()
    {
        let health = world.get::<Combat>(e).map_or(0.0, |c| c.health);
        let start = p.start_health.unwrap_or(0.0);
        let fraction = if start > 0.0 { health / start } else { 0.0 };
        *c = *max * (fraction - f.subtract_condition).clamp(0.0, 1.0);
    }
    crate::deployable::signs::content::on_picked_up_pre_item_move(world, e, &mut item);
    crate::deployable::signs::sculpture_data::on_picked_up_pre_item_move(world, e, &mut item);
    give_item(world, player, item, GiveReason::PickedUp);
    if let Some(LootInventory(mut c)) = world.entity_mut(e).take::<LootInventory>() {
        c.items.sort_by_key(|i| i.position);
        for item in c.items {
            give_item(world, player, item, GiveReason::PickedUp);
        }
    }
    kill::kill(world, e);
}

/// `ClientRPC(Player, "Client_ShowFormattedErrorToast", format.token, arg0.token)`; the item's
/// display-name token is its shortname [inferred: vanilla's item tokens equal their shortnames].
fn error_toast(world: &mut World, player: Entity, e: Entity, format: &str, arg0: &str) {
    let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let mut args = Vec::new();
    for s in [format, arg0] {
        args.extend((s.len() as u32).to_le_bytes());
        args.extend(s.as_bytes());
    }
    let name = world.resource::<StringPool>().get("Client_ShowFormattedErrorToast");
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}
