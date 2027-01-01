//! Removing a networkable from the world.

use bevy_ecs::prelude::*;
use rsf_net::{DestroyMode, EntityDestroy};

use super::groups::Groups;
use super::{NetIndex, Networkable};
use crate::net::{SendInfo, encode};

/// port: BaseNetworkable.Kill(DestroyMode,bool) — `DestroyMode.None`
#[crate::probe::hit]
#[track_caller]
pub fn kill(world: &mut World, e: Entity) {
    kill_mode(world, e, DestroyMode::NONE);
}

/// port: BaseNetworkable.Kill — children first (a player's held entities); `DoServerDestroy`'s
/// `SetParent(null)` runs `UpdateNetworkGroup` (a moved entity, e.g. a sunk junk pile, changes
/// cell first: its lost viewers get one EntityDestroy, the new cell's the pair below); then
/// `TerminateOnClient(mode)` (EntityDestroy to the group's subscribers), then `TerminateOnServer`:
/// `Networkable.Destroy` → `SwitchGroup(null)` → `OnNetworkSubscribersLeave` sends the same
/// subscribers a second EntityDestroy, mode 0 (Networkable.cs:62-73, BaseNetworkable.cs:1451-1462;
/// vanilla captures carry both). Queued snapshots of it are skipped when flushed.
#[crate::probe::hit]
#[track_caller]
pub fn kill_mode(world: &mut World, e: Entity, mode: DestroyMode) {
    // IsDestroyed is set before DestroyShared, so a Kill from inside destroy (pool mountable's dismount) is a no-op
    if is_dying(world, e) {
        return;
    }
    if crate::plugins::hooks::entity_kill(world, e) {
        return;
    }
    let prev = crate::determinism::spawnlog::kill_site(Some(std::panic::Location::caller()));
    if let Some(mut i) = world.get_resource_mut::<NetIndex>() {
        i.1.dying.push(e);
    }
    destroy(world, e, mode);
    if let Some(mut i) = world.get_resource_mut::<NetIndex>() {
        i.1.dying.retain(|&d| d != e);
    }
    crate::determinism::spawnlog::kill_site(prev);
}

/// Whether `e` is in its own `Kill`: `IsDestroyed`, its object still there.
pub fn is_dying(world: &World, e: Entity) -> bool {
    world.get_resource::<NetIndex>().is_some_and(|i| i.1.dying.contains(&e))
}

fn destroy(world: &mut World, e: Entity, mode: DestroyMode) {
    if super::networkable_port::is_destroyed(world, e) {
        return;
    }
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else {
        return;
    };
    crate::deployable::boat_station::on_killed(world, e);
    crate::vehicle::horse_hitch::on_kill(world, e);
    crate::vehicle::pool_vehicle::pool_destroy_shared(world, e);
    crate::deployable::games::card_payout_port::do_server_destroy(world, e);
    crate::deployable::car_lift::on_kill(world, e);
    crate::vehicle::loot::drop_storage_unit(world, e);
    crate::vehicle::loot::module_storage_do_server_destroy(world, e);
    crate::vehicle::engine::wagon_crates::do_server_destroy(world, e);
    crate::deployable::rentable::do_server_destroy(world, e);
    if crate::vehicle::camper_loot::is_camper(world, e) {
        crate::vehicle::camper_loot::do_server_destroy(world, e);
    }
    if crate::vehicle::mount::is_mountable(world, e) {
        crate::vehicle::mountable_port::do_server_destroy(world, e);
    }
    crate::vehicle::vine::do_server_destroy(world, e);
    crate::vehicle::zipline::ride::do_server_destroy(world, e);
    crate::io::tank::on_kill(world, e);
    crate::loot::fridge::do_server_destroy(world, e);
    super::file_storage::do_server_destroy(world, e);
    crate::io::spawn::on_kill(world, e);
    crate::autoturret::on_kill(world, e);
    crate::deployable::sam::on_kill(world, e);
    crate::deployable::turrets::on_kill(world, e);
    crate::deployable::elevator::on_kill(world, e);
    crate::vehicle::balloon_equip::on_kill(world, e);
    crate::livestock::lifecycle::on_destroy(world, e);
    crate::events::dungeon_destroy::before_base(world, e);
    cancel_destroyed_invokes(world, e);
    crate::deployable::car_lift::zone::on_car_killed(world, e);
    children_on_parent_removed(world, e, id);
    crate::deployable::small::legacy_shelter::do_server_destroy(world, e);
    crate::deployable::boat_station_owner::do_server_destroy(world, e);
    crate::vehicle::car_body_detach::destroyed(world, e);
    super::sync_vars::stop_sync_vars(world, e);
    crate::animal::brain::food::destroy_shared(world, e);
    crate::deep_sea_portals::on_kill(world, e);
    super::entity_tree_port::remove(world, e, false);
    crate::animal::brain::fire::remove(world, e);
    crate::events::dungeon_destroy::after_base(world, e);
    crate::spawn_group::on_destroy(world, e);
    crate::base::oven_life::on_kill(world, e);
    crate::loot::on_destroy(world, e);
    crate::blueprints::player::forget(world, e);
    crate::building::world_list::on_kill(world, e);
    crate::farming::on_kill(world, e);
    super::bot_colliders::remove(world, e);
    crate::npc::brain::wake_trigger::player_added_or_removed(world, e);
    super::bot_ids::free(world, e);
    // A limited held entity leaves for Limbo here: its viewers get one EntityDestroy, its owner
    // two (vanilla captures: `destroy …(held)` ×2, `(other)` ×1).
    if world.get::<super::saved::LimitNetworking>(e).is_some() && super::held::owner_player(world, e).is_some() {
        super::held::unparent(world, e);
    }
    crate::determinism::spawnlog::parented(world, e, None);
    super::regroup::kill_regroup(world, e);
    let Some(net) = world.get::<Networkable>(e).cloned() else {
        return;
    };
    if let Some(g) = net.group {
        let subs = world.resource::<Groups>().subscribers(g).to_vec();
        for mode in [mode, DestroyMode::NONE] {
            if !subs.is_empty()
                && let Some(data) = encode(&EntityDestroy { id: net.id.0, mode })
            {
                world
                    .resource_mut::<crate::net::Outbox>()
                    .broadcast(subs.clone(), &data, SendInfo::RELIABLE);
            }
        }
        world.resource_mut::<Groups>().leave(g, net.id);
    }
    world.resource_mut::<NetIndex>().0.remove(&net.id);
    crate::probe::trace::note_killed(world, e, net.id.0);
    crate::parent::host_gone::on_disable(world, e);
    crate::stability::update_surroundings_on_destroy(world, e);
    super::colliders::remove_colliders(world, e);
    if world.get::<super::trees::Billboard>(e).is_some()
        && let Some(tf) = world.get::<super::Transform>(e).copied()
    {
        crate::gather::tree_addition::try_kill(world, e);
        super::trees::on_tree_destroyed(world, net.id, tf.position);
    }
    if let Some(s) = world.get::<super::spawn::Spawnable>(e).copied() {
        world
            .get_resource_or_init::<super::spawn::Despawned>()
            .0
            .push(s);
    }
    crate::combat::corpse::drop_items(world, e);
    crate::deployable::signs::reset_sync_vars(world, e);
    // TerminateOnServer's InvalidateNetworkCache
    super::net_cache::invalidate(world, e);
    world.resource_mut::<super::NetIndex>().1.map_images.remove(&e);
    super::invoke_tick::destroy_object(world, e);
}

/// What `Kill` cancels itself, in its order; every other invoke of `e` keeps its row while the object lives (`invoke_tick::destroy_object`).
const CANCELLED_BY_KILL: [&str; 8] = [
    // BasePlayer.OnKilled
    crate::metabolism::offline::METHOD,
    // DoServerDestroy: PowergridManager, WaterTreatmentWaterTank, LootContainer's `CancelLootRefreshCountdown`, BaseEntity's `ToggleNetworkPositionTick(false)`
    crate::io::grid::SERVER_TICK,
    crate::io::grid::DETERIORATION_TICK,
    crate::io::spawn_invokes::TICK_PRESSURE,
    crate::loot::refresh_clock::SPAWN_LOOT,
    crate::npc::poses::NPT,
    // DestroyOutsideMonument.OnDisable and NoPlayersIOReset.OnDisable (`SetActive(false)`)
    crate::world::destroy_outside_monument_port::CHECK,
    crate::io::no_players_reset::CHECK,
];

/// port: LootContainer.DoServerDestroy's `CancelLootRefreshCountdown`, BaseEntity.DoServerDestroy's
/// `ToggleNetworkPositionTick(false)` and the rest of [`CANCELLED_BY_KILL`].
#[crate::probe::hit]
fn cancel_destroyed_invokes(world: &mut World, e: Entity) {
    use super::invoke_handler::{InvokeHandler, Key};
    use super::invoke_tick::Handler;
    let npt = crate::npc::poses::NPT;
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        for method in CANCELLED_BY_KILL {
            h.cancel_running(Key::named(e, method));
        }
    }
    if let Some(mut h) = world.get_resource_mut::<super::invoke_fixed::InvokeHandlerFixedTime>() {
        h.list_mut().cancel_running(Key::named(e, npt));
    }
}

/// port: BaseEntity.DoServerDestroy's `children.ToArray()` loop — one pass in `children` order, each
/// child's `OnParentRemoved`.
#[crate::probe::hit]
fn children_on_parent_removed(world: &mut World, e: Entity, id: super::NetId) {
    let riders = crate::parent::riders_of(world, e);
    let mut kids = super::held::children_of(world, id);
    kids.extend(crate::base::slots::children_of(world, id));
    kids.extend(crate::children::children_of(world, e));
    kids.extend(crate::events::heli::helis_of(world, e));
    kids.extend(crate::weapons::explosive::stick::stuck_on(world, e));
    kids.extend(riders.iter().copied());
    for child in crate::children::links::in_add_order(world, e, kids) {
        if riders.contains(&child) {
            crate::parent::on_parent_removed(world, child);
        } else {
            on_parent_removed(world, child);
        }
    }
}

/// The virtual `OnParentRemoved()` but the player's: the base `Kill()`, or
/// `item_physics::parented`'s for a dropped item, or
/// port: TimedExplosive.OnParentRemoved — `UnStick()`.
/// port: DeployedRecorder.OnParentRemoved — `UnStick()`.
/// port: PagerEntity.OnParentRemoved — `SetParent(null)`, its local pose kept as the world's.
/// port: WaterPurifier.OnParentRemoved — `Kill(Gib)`.
#[crate::probe::hit]
fn on_parent_removed(world: &mut World, e: Entity) {
    if world.get::<super::world_item::WorldItem>(e).is_some() {
        crate::item_physics::parented::on_parent_removed(world, e);
    } else if crate::weapons::explosive::stick::sticks(world, e) {
        crate::weapons::explosive::stick::unstick(world, e);
    } else if crate::deployable::ctx::is(world, e, "PagerEntity") {
        crate::children::parenting::set_parent(world, e, None, 0, false, true);
    } else if crate::deployable::ctx::is(world, e, "WaterPurifier") {
        kill_mode(world, e, DestroyMode::GIB);
    } else {
        kill(world, e);
    }
}
