//! `ChickenCoop` (egg submission, stats, sun check, food/water slots, egg production) and
//! `FarmableAnimal` (naming, petting; needs: `animal`). Hatching: `coop_hatch`. No chicken AI.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{ChickenCoopStatusUpdate, Entity as ProtoEntity, FarmableAnimalStatus};

use super::{Timer, timer};
use crate::base::flags::{RESERVED1, RESERVED3};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::deployable::small::coop_port::{self, AnimalStatus};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::truth::ItemDefinitions;

/// `ChickenCoop.MaxChickens` (every coop prefab).
pub(super) const MAX_CHICKENS: usize = 4;
/// `GestureConfig.gestureId` of `Gesture.Petting` (the FarmableAnimal's `PettingGesture`), as
/// vanilla's `Client_StartGesture` carries it.
const PETTING_GESTURE: u32 = 138_973_376;

/// `ChickenCoop.ChickenHatchTimeMinutes` (the deployed prefab's).
const HATCH_TIME_MINUTES: f32 = 2.0;

/// `ChickenCoop.Animals`: the saved chickens, then each submitted egg.
#[derive(Component, Debug, Clone, Default)]
pub struct Coop {
    pub animals: Vec<AnimalStatus>,
}

/// `FarmableAnimal.AnimalName`.
#[derive(Component, Debug, Clone, Default)]
pub struct AnimalName(pub String);

/// port: ChickenCoop.Load — the saved chickens.
/// port: ChickenCoop.PostServerLoad — a coop saved while hatching resumes its check.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "ChickenCoop") {
        return;
    }
    let now = ctx::now(world);
    let saved = world.get::<Restored>(e).and_then(|r| r.0.chicken_coop.as_deref());
    let animals = saved.map_or_else(Vec::new, |c| c.chickens.iter().map(|s| coop_port::animal_status_copy_from(s, now)).collect());
    world.entity_mut(e).insert((Coop { animals }, SunValue(0.0)));
    let first = crate::rand::unpinned_range(world, "ChickenCoop.ServerInit", 0.0, SUN_CHECK_RATE);
    ctx::invoke(world, e, timer(Timer::CoopSunCheck), first);
    if ctx::has(world, e, RESERVED1) {
        super::coop_hatch::start_check(world, e);
    }
}

/// `ChickenCoop.Save`'s part of `msg`.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(coop) = world.get::<Coop>(e) {
        msg.chicken_coop = Some(Box::new(coop_port::save(&coop.animals, info.time)));
    }
}

/// `ChickenCoop.currentSunValue`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SunValue(pub f32);

/// `ChickenCoop.SunCheckRate` (every coop prefab).
const SUN_CHECK_RATE: f32 = 10.0;

/// `ChickenCoop.SunSampler` in prefab space (position, rotation xyzw), from bones.json.
const SUN_SAMPLER: ([f32; 3], [f32; 4]) = ([0.0, 1.65, 0.0], [-0.707_107_07, 0.0, 0.0, 0.707_106_5]);

/// `ScheduleWorkQueue` every `SunCheckRate` (the coop queue runs the job this frame).
pub fn schedule_work_queue(world: &mut World, e: Entity) {
    ctx::invoke(world, e, timer(Timer::CoopSunCheck), SUN_CHECK_RATE);
    if world.get::<Coop>(e).is_some_and(|c| !c.animals.is_empty()) {
        update_sun_value(world, e);
    }
}

/// port: ChickenCoop.UpdateSunValue — 0 at night; else `InverseLerp(0.1, 0.6, sampler·sun)`,
/// 0 when the sampler cannot see 100 m towards the sun.
#[crate::probe::hit]
fn update_sun_value(world: &mut World, e: Entity) {
    let value = sun_value(world, e).unwrap_or(0.0);
    world.entity_mut(e).insert(SunValue(value));
}

fn sun_value(world: &World, e: Entity) -> Option<f32> {
    use crate::math::unity::builtins::euler3 as euler;
    use rsf_physics::math::unity::{mul_hierarchy, rotate_native, transform_point_native};
    use rsf_physics::{quat, v3};
    if crate::metabolism::sun::is_night(world) {
        return Some(0.0);
    }
    let dir = crate::metabolism::sun::direction(world)?;
    let tf = world.get::<crate::entity::Transform>(e)?;
    let q = euler(tf.rotation.x, tf.rotation.y, tf.rotation.z);
    let ([px, py, pz], [x, y, z, w]) = SUN_SAMPLER;
    let fwd = rotate_native(mul_hierarchy(q, quat(x, y, z, w)), v3(0.0, 0.0, 1.0));
    let pos = transform_point_native(q, v3(tf.position.x, tf.position.y, tf.position.z), v3(1.0, 1.0, 1.0), v3(px, py, pz));
    let to = v3(pos.x + dir.x * 100.0, pos.y + dir.y * 100.0, pos.z + dir.z * 100.0);
    let w = f64::from;
    let dot = (w(fwd.x) * w(dir.x) + w(fwd.y) * w(dir.y) + w(fwd.z) * w(dir.z)) as f32;
    let value = (((w(dot) - w(0.1)) / (w(0.6) - w(0.1))) as f32).clamp(0.0, 1.0);
    if value > 0.0 && !crate::entity::guards::can_see(world, e, pos, to) {
        return Some(0.0);
    }
    Some(value)
}

/// `ChickenCoop.IsInSun`.
pub fn is_in_sun(world: &World, e: Entity) -> bool {
    world.get::<SunValue>(e).is_some_and(|s| s.0 > 0.0)
}

/// `Item.UseItem()` on the coop's item in `slot`; false when the slot is empty.
pub fn use_slot(world: &mut World, e: Entity, slot: i32) -> bool {
    let Some(uid) = world.get::<LootInventory>(e).and_then(|inv| inv.0.slot(slot).map(|i| inv.0.items[i].uid)) else {
        return false;
    };
    use_one(world, e, uid);
    true
}

fn use_one(world: &mut World, e: Entity, uid: u64) {
    crate::vehicle::engine::torpedo::use_storage_item(world, e, uid);
    if world.get::<LootInventory>(e).is_some_and(|c| c.0.find(uid).is_some()) {
        super::bench::loot_dirty(world, e);
    }
}

/// port: ChickenCoop.SpawnFoodProduction — one new item into slot 3 (reserved slot lifted):
/// stacked onto the slot's, else placed there; removed when it does not fit.
#[crate::probe::hit]
pub fn spawn_food_production(world: &mut World, e: Entity, shortname: &str) {
    let Some(id) = world.resource::<ItemDefinitions>().by_name(shortname).map(|d| d.itemid) else { return };
    let Some(mut item) = crate::item_create::create(world, id, 1) else { return };
    let Some(mut inv) = world.get_mut::<LootInventory>(e) else { return };
    match inv.0.slot(FOOD_PRODUCTION_SLOT) {
        Some(i) => {
            let max = inv.0.max_stackable(&inv.0.items[i]);
            let held = &mut inv.0.items[i];
            if held.itemid != id || held.amount + 1 > max {
                return;
            }
            held.amount += 1;
        }
        None => {
            item.position = FOOD_PRODUCTION_SLOT;
            if inv.0.insert(item).is_err() {
                return;
            }
        }
    }
    inv.0.dirty = true;
    super::bench::loot_dirty(world, e);
}

/// `ChickenCoop.FoodProductionSlot`.
const FOOD_PRODUCTION_SLOT: i32 = 3;

/// port: ChickenCoop.RequestAnimalStats — `OnReceivedChickenStats` with each spawned chicken's
/// status (`FarmableAnimal.SaveToData`).
#[crate::probe::hit]
pub fn request_animal_stats(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let ids: Vec<u64> = world.get::<Coop>(rpc.target).map_or_else(Vec::new, |c| c.animals.iter().map(|a| a.spawned_animal).collect());
    let status = |id: u64| {
        let mut msg = ProtoEntity::default();
        super::animal::save(world, super::coop_hatch::spawned(world, id)?, &mut msg);
        Some(FarmableAnimalStatus { animal: NetworkableId(id), data: Some(msg.farmable_animal.unwrap_or_default()) })
    };
    let update = ChickenCoopStatusUpdate { animals: ids.into_iter().filter_map(status).collect() };
    let args = update.to_bytes().unwrap_or_default();
    ctx::rpc_player(world, rpc.target, rpc.player, "OnReceivedChickenStats", Args(args));
    Ok(())
}

/// port: ChickenCoop.SubmitEggForHatching — not hatching (`Reserved1`) nor full (`Reserved3`),
/// an egg in slot 0 and the player looting this coop: one egg used, an animal added, both flags
/// set (SendNetworkUpdate), the 10 s `CheckEggHatchState` repeat started.
#[crate::probe::hit]
pub fn submit_egg(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if ctx::has(world, e, RESERVED3) || ctx::has(world, e, RESERVED1) {
        return Ok(());
    }
    let egg = world.resource::<ItemDefinitions>().by_name("egg").map(|d| d.itemid);
    let looting = world.get::<Looting>(rpc.player).and_then(|l| l.source) == Some(e);
    let Some(inv) = world.get::<LootInventory>(e) else {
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
    use_one(world, e, uid);
    let egg = AnimalStatus { spawned_animal: 0, time_until_hatch: ctx::now(world) + HATCH_TIME_MINUTES * 60.0 };
    let Some(mut coop) = world.get_mut::<Coop>(e) else { return Ok(()) };
    coop.animals.push(egg);
    let n = coop.animals.len();
    ctx::set_local(world, e, RESERVED1, true);
    ctx::set_local(world, e, RESERVED3, n >= MAX_CHICKENS);
    super::coop_hatch::start_check(world, e);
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
/// group), love + 15. The animal's facing is not modelled.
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
    let blocking = |p: &crate::entity::player::Player| p.model_state.flags & crate::entity::shield::MODEL_BLOCKING != 0;
    if world.get(rpc.player).is_some_and(blocking) || crate::entity::player_stall::in_gesture(world, rpc.player) {
        return Ok(());
    }
    super::animal::petted(world, e);
    ctx::set(world, e, RESERVED1, true);
    ctx::invoke(world, e, timer(Timer::ClearPetted), 5.0);
    ctx::rpc_group(world, e, "OnPetted", Args::new());
    crate::notify::gesture::start_by_id(world, rpc.player, PETTING_GESTURE, crate::notify::gesture::Source::ServerAction, true);
    Ok(())
}

/// port: FarmableAnimal.ClearPettedFlag
#[crate::probe::hit]
pub fn clear_petted(world: &mut World, e: Entity) {
    ctx::set(world, e, RESERVED1, false);
}
