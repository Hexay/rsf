//! `ChickenCoop` (egg submission, stats) and `FarmableAnimal` (naming, petting). No needs
//! simulation, hatching or chicken AI: a submitted egg is counted and never hatches.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::ChickenCoopStatusUpdate;

use super::{Timer, timer};
use crate::base::flags::{RESERVED1, RESERVED3};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::truth::ItemDefinitions;

/// `ChickenCoop.MaxChickens` (every coop prefab).
const MAX_CHICKENS: usize = 4;
/// `GestureConfig.gestureId` of `Gesture.Petting` (the FarmableAnimal's `PettingGesture`), as
/// vanilla's `Client_StartGesture` carries it.
const PETTING_GESTURE: u32 = 138_973_376;

/// `ChickenCoop.Animals`: the saved chickens, then each submitted egg.
#[derive(Component, Debug, Clone, Default)]
pub struct Coop {
    pub animals: usize,
}

/// `FarmableAnimal.AnimalName`.
#[derive(Component, Debug, Clone, Default)]
pub struct AnimalName(pub String);

/// port: ChickenCoop.Load — the saved chickens' count.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "ChickenCoop") {
        return;
    }
    let animals = world
        .get::<Restored>(e)
        .and_then(|r| r.0.chicken_coop.as_deref())
        .map_or(0, |c| c.chickens.len());
    world.entity_mut(e).insert(Coop { animals });
}

/// port: ChickenCoop.RequestAnimalStats — `OnReceivedChickenStats` with each spawned chicken's
/// status; ours never spawn one, so the list is empty.
#[crate::probe::hit]
pub fn request_animal_stats(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let args = ChickenCoopStatusUpdate::default().to_bytes().unwrap_or_default();
    ctx::rpc_player(world, rpc.target, rpc.player, "OnReceivedChickenStats", Args(args));
    Ok(())
}

/// port: ChickenCoop.SubmitEggForHatching — not hatching (`Reserved1`) nor full (`Reserved3`),
/// an egg in slot 0 and the player looting this coop: one egg used, an animal added, both flags
/// set (SendNetworkUpdate). The 10 s `CheckEggHatchState` repeat is not run (TODO: hatching).
#[crate::probe::hit]
pub fn submit_egg(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if ctx::has(world, e, RESERVED3) || ctx::has(world, e, RESERVED1) {
        return Ok(());
    }
    let egg = world.resource::<ItemDefinitions>().by_name("egg").map(|d| d.itemid);
    let looting = world.get::<Looting>(rpc.player).and_then(|l| l.source) == Some(e);
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else {
        return Ok(());
    };
    let Some(i) = inv.0.slot(0).filter(|&i| Some(inv.0.items[i].itemid) == egg) else {
        rpc.reject("no egg in slot 0");
        return Ok(());
    };
    if !looting {
        rpc.reject("not looting this coop");
        return Ok(());
    }
    let uid = inv.0.items[i].uid;
    let n = crate::plugins::item_hooks::item_use_in(world, e, uid, 1);
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else {
        return Ok(());
    };
    if let Some(i) = inv.0.find(uid)
        && crate::item::take::use_item(&mut inv.0.items[i], n)
    {
        inv.0.items.remove(i);
    }
    inv.0.dirty = true;
    super::bench::loot_dirty(world, e);
    let n = world.get::<Coop>(e).map_or(0, |c| c.animals) + 1;
    world.entity_mut(e).insert(Coop { animals: n });
    ctx::set_local(world, e, RESERVED1, true);
    ctx::set_local(world, e, RESERVED3, n >= MAX_CHICKENS);
    ctx::update(world, e);
    Ok(())
}

/// port: FarmableAnimal.RequestNameChange — `CanBuild`, a non-blank name (≤ 12) → SendNetworkUpdate.
#[crate::probe::hit]
pub fn request_name_change(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !crate::privilege::lookup::can_build(world, rpc.player) {
        rpc.reject("CanBuild");
        return Ok(());
    }
    let name = rpc.read().game_string(12).or_kick(rpc)?;
    if name.trim().is_empty() {
        return Ok(());
    }
    world.entity_mut(rpc.target).insert(AnimalName(name));
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: FarmableAnimal.ServerPetChicken → CanPetChicken — not petted (`Reserved1`) or
/// `Reserved3`, the player not mounted: `Reserved1` (SendNetworkUpdate) cleared after 5 s,
/// `OnPetted` to the group, the petting gesture on the player (`Client_StartGesture` to its
/// group). Not checked: blocking, an ongoing gesture; love and facing are not modelled.
#[crate::probe::hit]
pub fn pet(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if ctx::has(world, e, RESERVED1) || ctx::has(world, e, RESERVED3) {
        return Ok(());
    }
    if world.get::<crate::vehicle::Mounted>(rpc.player).is_some() {
        rpc.reject("mounted");
        return Ok(());
    }
    ctx::set(world, e, RESERVED1, true);
    ctx::invoke(world, e, timer(Timer::ClearPetted), 5.0);
    ctx::rpc_group(world, e, "OnPetted", Args::new());
    ctx::rpc_group(world, rpc.player, "Client_StartGesture", Args::new().u32(PETTING_GESTURE));
    Ok(())
}

/// port: FarmableAnimal.Save — the name over the saved record's (needs and love not modelled).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if let Some(n) = world.get::<AnimalName>(e) {
        msg.farmable_animal.get_or_insert_with(Default::default).animal_name = Some(n.0.clone());
    }
}

/// port: FarmableAnimal.ClearPettedFlag
#[crate::probe::hit]
pub fn clear_petted(world: &mut World, e: Entity) {
    ctx::set(world, e, RESERVED1, false);
}
