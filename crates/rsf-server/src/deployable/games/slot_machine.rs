//! The casino's slot machine: its results, multiplier and spin time are in `Restored.slot_machine`, the stake
//! in slot 0 and the winnings in slot 1 of its `SlotMachineStorage` child.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SlotMachine};
use rsf_unity::dotnet_random::DotnetRandom;

use super::slot_payout::{Settings, Win, settings};
use super::{Timer, timer};
use crate::base::flags::{RESERVED1, RESERVED2};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::item::gate::Gate;
use crate::item::moves::MAIN;
use crate::loot::{LootInventory, component_take};
use crate::math::cast::{MonoClamp, f64_i32};
use crate::truth::ItemDefinitions;
use crate::vehicle::mount::Mounted;

const STAKE: i32 = 0;
const WINNINGS: i32 = 1;

/// What vanilla does not save: `CurrentSpinPlayer`, and the storage's `Amount`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SlotSpin {
    pub(super) player: Option<Entity>,
    pub(super) amount: i32,
}

pub(super) fn state_mut(world: &mut World, machine: Entity) -> Option<Mut<'_, SlotMachine>> {
    world.get_mut::<Restored>(machine)?.filter_map_unchanged(|r| r.0.slot_machine.as_deref_mut())
}

pub(super) fn state(world: &World, machine: Entity) -> Option<&SlotMachine> {
    world.get::<Restored>(machine)?.0.slot_machine.as_deref()
}

fn storage(world: &mut World, machine: Entity) -> Option<Entity> {
    crate::children::parented_children(world, machine).into_iter().find(|&c| ctx::is(world, c, "SlotMachineStorage"))
}

fn stake(world: &World, storage: Entity) -> i32 {
    let Some(LootInventory(c)) = world.get(storage) else { return 0 };
    c.slot(STAKE).map_or(0, |i| c.items[i].amount)
}

fn mounted(world: &World, player: Entity, machine: Entity) -> bool {
    world.get::<Mounted>(player).is_some_and(|m| m.seat == machine)
}

/// The machine or its storage, whichever is loaded last, takes over the loaded stake as `Amount`
/// (vanilla's inventory load runs `OnInventoryDirty`). Load (fromDisk) clears the spinning flag.
pub fn server_init(world: &mut World, e: Entity) {
    if ctx::is(world, e, "SlotMachine") {
        ctx::set_local(world, e, RESERVED2, false);
        if let Some(mut r) = world.get_mut::<Restored>(e) {
            r.0.slot_machine.get_or_insert_with(|| Box::new(SlotMachine { multiplier: 1, ..Default::default() }));
        }
        let amount = storage(world, e).map_or(0, |s| stake(world, s));
        world.entity_mut(e).insert(SlotSpin { player: None, amount });
    } else if ctx::is(world, e, "SlotMachineStorage") {
        let amount = stake(world, e);
        if let Some(mut s) = crate::children::parent_of(world, e).and_then(|m| world.get_mut::<SlotSpin>(m)) {
            s.amount = amount;
        }
    }
}

/// SlotMachine.Spawn's `StorageInstance.Set`.
pub fn set_storage(world: &mut World, machine: Entity, storage: Entity) {
    let id = NetworkableId(ctx::net_id(world, storage));
    if let Some(mut s) = state_mut(world, machine) {
        s.storage_id = id;
    }
}

/// port: SlotMachine.Save — the fields are the record's; `isSpinning` is the live flag.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(m) = msg.slot_machine.as_mut() {
        m.is_spinning = ctx::has(world, e, RESERVED2);
    }
}

/// port: SlotMachineStorage.OnInventoryDirty
#[crate::probe::hit]
pub fn on_inventory_dirty(world: &mut World, storage: Entity) {
    let amount = stake(world, storage);
    update_amount(world, storage, amount);
}

/// port: SlotMachineStorage.UpdateAmount
#[crate::probe::hit]
fn update_amount(world: &mut World, storage: Entity, amount: i32) {
    let Some(machine) = crate::children::parent_of(world, storage) else { return };
    let Some(mut s) = world.get_mut::<SlotSpin>(machine).filter(|s| s.amount != amount) else { return };
    s.amount = amount;
    on_betting_scrap_updated(world, machine, amount);
    ctx::rpc_group(world, storage, "RPC_UpdateAmount", Args::new().i32(amount));
}

/// port: SlotMachine.OnBettingScrapUpdated
#[crate::probe::hit]
fn on_betting_scrap_updated(world: &mut World, machine: Entity, amount: i32) {
    let (Some(set), Some(s)) = (settings(world, machine), state(world, machine)) else { return };
    let enough = amount as f32 >= set.spin_cost * s.multiplier as f32;
    ctx::set(world, machine, RESERVED1, enough);
}

/// port: SlotMachine.RPC_Deposit
#[crate::probe::hit]
pub fn rpc_deposit(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !ctx::has(world, rpc.target, RESERVED2)
        && let Some(s) = storage(world, rpc.target)
    {
        crate::loot::panel::player_open_loot(world, rpc.player, s);
    }
    Ok(())
}

/// port: SlotMachine.Server_RequestMultiplierChange
#[crate::probe::hit]
pub fn request_multiplier_change(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let machine = rpc.target;
    if !mounted(world, rpc.player, machine) || ctx::has(world, machine, RESERVED2) {
        return Ok(());
    }
    let multiplier = rpc.read().i32().or_kick(rpc)?.mono_clamp(1, 5);
    if let Some(mut s) = state_mut(world, machine) {
        s.multiplier = multiplier;
    }
    let amount = storage(world, machine).map_or(0, |s| stake(world, s));
    on_betting_scrap_updated(world, machine, amount);
    ctx::update(world, machine);
    Ok(())
}

/// port: SlotMachine.RPC_Spin
#[crate::probe::hit]
pub fn rpc_spin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (player, machine) = (rpc.player, rpc.target);
    if ctx::has(world, machine, RESERVED2) || !mounted(world, player, machine) {
        return Ok(());
    }
    let (Some(set), Some(storage)) = (settings(world, machine), storage(world, machine)) else { return Ok(()) };
    let cost = f64_i32(f64::from(set.spin_cost)) * state(world, machine).map_or(1, |s| s.multiplier);
    if stake(world, storage) < cost {
        rpc.reject("too little scrap");
        return Ok(());
    }
    if let Some(mut s) = world.get_mut::<SlotSpin>(machine) {
        s.player = Some(player);
    }
    crate::loot::panel::clear(world, player);
    let left = pay(world, storage, cost);
    update_amount(world, storage, left);
    ctx::set(world, machine, RESERVED2, true);
    let results = spin_results(world, machine, &set);
    let now = ctx::now(world);
    if let Some(mut s) = state_mut(world, machine) {
        (s.old_result1, s.old_result2, s.old_result3) = (s.new_result1, s.new_result2, s.new_result3);
        [s.new_result1, s.new_result2, s.new_result3] = results;
        s.spin_time = now;
    }
    // (sbyte): a face is 0..=15
    ctx::rpc_group(world, machine, "RPC_OnSpin", Args(results.map(|r| r.to_le_bytes()[0]).to_vec()));
    ctx::invoke(world, machine, timer(Timer::SlotCheckPayout), set.spin_duration);
    Ok(())
}

/// `cost` off the stake: what is left of it.
fn pay(world: &mut World, storage: Entity, cost: i32) -> i32 {
    let Some(mut inv) = world.get_mut::<LootInventory>(storage) else { return 0 };
    let c = &mut inv.0;
    let Some(i) = c.slot(STAKE) else { return 0 };
    c.dirty = true;
    if c.items[i].amount > cost {
        c.items[i].amount -= cost;
        return c.items[i].amount;
    }
    let uid = c.items[i].uid;
    c.remove(uid);
    0
}

/// port: SlotMachine.CalculateSpinResults
/// TODO(exact): an index outside the payouts throws in vanilla.
#[crate::probe::hit]
fn spin_results(world: &mut World, machine: Entity, set: &Settings) -> [i32; 3] {
    let forced = crate::conn::convars::int(world, "slotmachine.forcepayoutindex", -1);
    if let Some(row) = set.forced_row(forced) {
        return row;
    }
    [(); 3].map(|()| random_spin_result(world, machine))
}

/// port: SlotMachine.RandomSpinResult
#[crate::probe::hit]
fn random_spin_result(world: &mut World, machine: Entity) -> i32 {
    let seed = crate::rand::range_int(world, "SlotMachine.RandomSpinResult", 0, 1000);
    settings(world, machine).map_or(0, |set| set.face_at(DotnetRandom::new(seed).next_range(0, set.total_stops)))
}

/// port: SlotMachine.CalculatePayout
#[crate::probe::hit(vector = super::slot_vector::calculate_payout)]
pub(super) fn calculate_payout(world: &World, machine: Entity) -> Option<Win> {
    let s = state(world, machine)?;
    settings(world, machine)?.payout([s.new_result1, s.new_result2, s.new_result3])
}

/// port: SlotMachine.CheckPayout
#[crate::probe::hit]
pub fn check_payout(world: &mut World, machine: Entity) {
    let mut held = false;
    if let Some(win) = calculate_payout(world, machine)
        && let Some(set) = settings(world, machine)
    {
        let won = (win.amount + win.bonus) * state(world, machine).map_or(1, |s| s.multiplier);
        if let Some(storage) = storage(world, machine) {
            add_winnings(world, storage, win.itemid, won);
        }
        let player = world.get::<SlotSpin>(machine).and_then(|s| s.player);
        if let Some(p) = player.filter(|&p| mounted(world, p, machine)) {
            let name = world.resource::<ItemDefinitions>().get(win.itemid).map_or_else(String::new, |d| d.display_name.clone());
            crate::conn::chat::chat_add(world, p, format!("You received {won}x {name} for slots payout!"));
        }
        held = win.effect.is_some();
        let effect = win.effect.as_ref().unwrap_or(&set.default_effect);
        crate::combat::effects::run_on(world, effect, machine, 0, Vec3::ZERO, Vec3::ZERO, 0, 0);
    }
    if held {
        ctx::invoke(world, machine, timer(Timer::SlotSpinningReset), 4.0);
    } else {
        delayed_spinning_reset(world, machine);
    }
    if let Some(mut s) = world.get_mut::<SlotSpin>(machine) {
        s.player = None;
    }
}

/// TODO(exact): a win above the item's stack size (1000 scrap): what `MoveToContainer` leaves over is lost.
fn add_winnings(world: &mut World, storage: Entity, itemid: i32, won: i32) {
    let Some(inv) = world.get::<LootInventory>(storage) else { return };
    if let Some(i) = inv.0.slot(WINNINGS) {
        if let Some(mut inv) = world.get_mut::<LootInventory>(storage) {
            inv.0.items[i].amount += won;
            inv.0.dirty = true;
        }
    } else if let Some(mut item) = crate::item_create::create(world, itemid, won) {
        world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            if let Some(mut inv) = world.get_mut::<LootInventory>(storage) {
                crate::loot::deposit_place::place(&defs, &mut inv.0, &mut item, WINNINGS, &mut Gate::open());
                inv.0.dirty = true;
            }
        });
    }
    on_inventory_dirty(world, storage);
}

/// port: SlotMachine.DelayedSpinningReset
#[crate::probe::hit]
pub fn delayed_spinning_reset(world: &mut World, machine: Entity) {
    ctx::set(world, machine, RESERVED2, false);
}

/// port: SlotMachine.OnPlayerDismounted — the winnings to the player's main inventory.
#[crate::probe::hit]
pub fn on_player_dismounted(world: &mut World, machine: Entity, player: Entity) {
    if !ctx::is(world, machine, "SlotMachine") {
        return;
    }
    let Some(storage) = storage(world, machine) else { return };
    let Some(LootInventory(c)) = world.get(storage) else { return };
    let Some(item) = c.slot(WINNINGS).map(|i| c.items[i].clone()) else { return };
    let Some(main) = world.get::<PlayerInventory>(player).map(|inv| inv.containers.0[MAIN].uid) else { return };
    let uid = item.uid;
    let all = item.amount;
    component_take::take_out(world, player, storage, item, main, -1, all, |world, left| {
        if let Some(mut inv) = world.get_mut::<LootInventory>(storage) {
            component_take::settle_in(&mut inv.0, uid, left);
        }
        on_inventory_dirty(world, storage);
    });
}
