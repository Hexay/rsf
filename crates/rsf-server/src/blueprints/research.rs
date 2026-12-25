//! `ResearchTable`: an item and scrap for its blueprint.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::Bench;
use crate::base::flags::ON;
use crate::building::pay::remove_item;
use crate::deployable::ctx::{self, Rpc};
use crate::deployable::farm::bench::{is_static, loot_dirty, set_locked};
use crate::deployable::farm::{Timer, timer};
use crate::deployable::racks::env::WorldEnv;
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::item::Item;
use crate::loot::LootInventory;
use crate::loot::panel::{Looting, send_update};
use crate::persist::Persist;
use crate::truth::ItemDefinitions;
use crate::truth::blueprints::Blueprints;

const START: &str = "assets/prefabs/deployable/research table/effects/research-start.prefab";
const SUCCESS: &str = "assets/prefabs/deployable/research table/effects/research-success.prefab";
/// `ResearchTable.researchDuration` (both prefabs).
pub const DURATION: f32 = 10.0;
/// `ItemOwnershipPhrases.ResearchTable.token`.
const OWNERSHIP: &str = "ownership.research";
/// `server.defaultBlueprintResearchCost`. TODO(exact): the convar can't be set.
const DEFAULT_BLUEPRINT_COST: i32 = 10;

fn is_table(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "ResearchTable")
}

fn bench(world: &World, e: Entity) -> Option<&Bench> {
    world.get_resource::<Persist>()?.blueprints.benches.get(&e)
}

fn edit_bench(world: &mut World, e: Entity, f: impl FnOnce(&mut Bench)) {
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        f(p.blueprints.benches.entry(e).or_default());
    }
}

/// `ResearchTable.PlayerOpenLoot`: `user`, whether or not the panel then opens.
pub fn opening(world: &mut World, player: Entity, e: Entity) {
    if is_table(world, e) {
        edit_bench(world, e, |b| b.user = Some(player));
    }
}

/// `StartLootingEntity`'s `LastLootedByPlayer` (closing keeps it).
pub fn looted_by(world: &mut World, player: Entity, e: Entity) {
    if is_table(world, e) {
        edit_bench(world, e, |b| b.last_looter = Some(player));
    }
}

/// `ResearchTable.PlayerStoppedLooting`: no `user`, whoever closed it.
pub fn stopped_looting(world: &mut World, e: Entity) {
    if is_table(world, e) {
        edit_bench(world, e, |b| b.user = None);
    }
}

fn redirect(world: &World, itemid: i32) -> i32 {
    world.resource::<ItemDefinitions>().get(itemid).and_then(|d| d.redirect_of).unwrap_or(itemid)
}

/// port: ResearchTable.ScrapForResearch(ItemDefinition)
#[crate::probe::hit]
pub fn scrap_for_research(world: &World, itemid: i32) -> i32 {
    let id = redirect(world, itemid);
    if world.resource::<Blueprints>().learn(id).is_some_and(|l| l.default_blueprint) {
        return DEFAULT_BLUEPRINT_COST;
    }
    world.resource::<ItemDefinitions>().get(id).map_or(0, |d| d.research_cost)
}

/// port: ResearchTable.IsItemResearchable — era `None` allows every item.
#[crate::probe::hit]
fn is_item_researchable(world: &World, itemid: i32) -> bool {
    let learn = world.resource::<Blueprints>().learn(redirect(world, itemid));
    learn.is_some_and(|l| l.default_blueprint || l.researchable)
}

fn slot(world: &World, e: Entity, slot: i32) -> Option<Item> {
    let inv = &world.get::<LootInventory>(e)?.0;
    inv.slot(slot).map(|i| inv.items[i].clone())
}

/// port: ResearchTable.GetScrapItem
#[crate::probe::hit]
fn get_scrap_item(world: &World, e: Entity) -> Option<Item> {
    let scrap = world.resource::<ItemDefinitions>().by_name("scrap")?.itemid;
    slot(world, e, 1).filter(|i| i.itemid == scrap)
}

/// ResearchTable.ServerInit's `canAcceptItem = ItemFilter`.
pub fn server_init(world: &mut World, e: Entity) {
    if !is_table(world, e) {
        return;
    }
    let scrap = world.resource::<ItemDefinitions>().by_name("scrap").map_or(0, |d| d.itemid);
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        inv.0.accept = crate::item::container::Accept::Research { scrap };
    }
}

/// port: ResearchTable.DoResearch — the scrap is not looked at yet. `onlyOneUser` tables (static
/// ones) need the caller looting this one. TODO(exact): `CollectedForCrafting` (a weapon's
/// ammo goes to the player) and the achievement.
#[crate::probe::hit]
pub fn do_research(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if ctx::has(world, e, ON) || crate::plugins::interact_hooks::can_research(world, e, rpc.player) {
        return Ok(());
    }
    let Some(target) = slot(world, e, 0) else {
        rpc.reject("no item in slot 0");
        return Ok(());
    };
    let looting = world.get::<Looting>(rpc.player).and_then(|l| l.source) == Some(e);
    if target.amount > 1 || !is_item_researchable(world, target.itemid) || (is_static(world, e) && !looting) {
        rpc.reject("not researchable");
        return Ok(());
    }
    if rsf_plugins::subscribed(rsf_plugins::Hook::OnItemResearch) {
        let h = rsf_plugins::HookItem { item_id: target.itemid, amount: target.amount, skin: target.skin };
        crate::plugins::interact_hooks::item_research(world, e, rpc.player, h, target.uid);
    }
    let finished = crate::sim::realtime(world) + DURATION;
    edit_bench(world, e, |b| b.finished = Some(finished));
    ctx::invoke(world, e, timer(Timer::ResearchFinished), DURATION);
    set_locked(world, e, true);
    ctx::set_local(world, e, ON, true);
    ctx::update(world, e);
    send_update(world, rpc.player);
    crate::combat::effects::run_on(world, START, e, 0, PVec3::ZERO, PVec3::ZERO, 0, 0);
    Ok(())
}

/// The scrap paid and the item taken: the blueprint into slot 0, else dropped.
fn exchange(world: &mut World, e: Entity, target: &Item, scrap: &Item, cost: i32) {
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        if scrap.amount == cost {
            inv.0.remove(scrap.uid);
        } else if let Some(i) = inv.0.find(scrap.uid) {
            inv.0.items[i].amount -= cost;
        }
        inv.0.remove(target.uid);
        inv.0.dirty = true;
    }
    remove_item(world, target);
    let Some(base) = world.resource::<ItemDefinitions>().by_name("blueprintbase").map(|d| d.itemid) else { return };
    let Some(mut item) = crate::item_create::create(world, base, 1) else { return };
    if let Some(p) = bench(world, e).and_then(|b| b.last_looter) {
        crate::item_create::set_ownership_by(world, &mut item, p, OWNERSHIP);
    }
    item.instance_data.get_or_insert_with(Default::default).blueprint_target = redirect(world, target.itemid);
    let mut env = WorldEnv::new(world);
    if let Err(item) = env.put(item, e, 0) {
        env.drop_from(e, item);
    }
    loot_dirty(world, e);
    crate::combat::effects::run_on(world, SUCCESS, e, 0, PVec3::ZERO, PVec3::ZERO, 0, 0);
}

fn send_user(world: &mut World, e: Entity) {
    let user = bench(world, e).and_then(|b| b.user);
    if let Some(p) = user.filter(|&p| world.get_entity(p).is_ok()) {
        send_update(world, p);
    }
}

/// port: ResearchTable.ResearchAttemptFinished — short of scrap nothing is exchanged.
#[crate::probe::hit]
pub fn research_attempt_finished(world: &mut World, e: Entity) {
    if let (Some(target), Some(scrap)) = (slot(world, e, 0), get_scrap_item(world, e)) {
        let cost = scrap_for_research(world, target.itemid);
        if scrap.amount >= cost {
            exchange(world, e, &target, &scrap, cost);
        }
    }
    ctx::update_now(world, e);
    send_user(world, e);
    end_research(world, e);
}

/// port: ResearchTable.EndResearch
#[crate::probe::hit]
fn end_research(world: &mut World, e: Entity) {
    set_locked(world, e, false);
    ctx::set_local(world, e, ON, false);
    edit_bench(world, e, |b| b.finished = Some(0.0));
    ctx::update(world, e);
    send_user(world, e);
}

/// `researchFinishedTime` when this run set it; a loaded table's untouched one is `persist::clocks`'.
pub fn finished_time(world: &World, e: Entity) -> Option<f32> {
    bench(world, e)?.finished
}

/// `ResearchTable.Save` — a table placed in this run and never used has 0 to count from.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if !is_table(world, e) {
        return;
    }
    let finished = finished_time(world, e).or_else(|| msg.research_table.is_none().then_some(0.0));
    if let Some(at) = finished {
        msg.research_table = Some(Box::new(crate::deployable::small::saves_port::research_save(at, info.real_time(world))));
    }
}
