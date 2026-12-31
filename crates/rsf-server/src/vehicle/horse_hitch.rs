//! A horse hitched to a `HitchTrough` and eating from it. The trough's two `hitchableEntRef`s are its
//! `Restored` record's `ioEntity.genericEntRef1/2`, which `racks::save` writes.
//! TODO(exact): `ReplenishFromFood`'s `HorseModifiers.AddToHorse` and `ApplyDungCalories`, and
//! `EatDroppedFood` (the food trigger): none of the three has a server side.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};
use rsf_proto::generated::global::NetworkableId;

use super::Vehicle;
use super::engine::Engine;
use crate::base::flags::{self, RESERVED3};
use crate::deployable::ctx;
use crate::entity::bounds::world_frame;
use crate::entity::invoke_handler::{InvokeHandler, cancel_invoke, invoke_randomized};
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex};
use crate::truth::ItemDefinitions;
use crate::loot::LootInventory;
use crate::math::mathf;
use crate::math::unity::{self as u, transform};
use crate::physics::game_port::{TriggerInteraction, overlap_sphere};
use crate::truth::consume::ConsumableEffect;

pub const EAT: &str = "RidableHorse.EatFromHitch";
const SPOTS: [&str; 2] = ["HorseSpotLeft", "HorseSpotRight"];
const REACH: f32 = 2.5;
const DEPLOYED: i32 = 256;
/// `HitchTrough.caloriesToDecaySeconds`, then the horse prefab's `calorieToStaminaRatio`,
/// `hydrationToStaminaRatio`, `maxStaminaCoreFromWater` and `maxStamina` (entities.json).
const CALORIES_TO_DECAY_SECONDS: f32 = 36.0;
const CALORIE_TO_STAMINA: f32 = 0.075;
const HYDRATION_TO_STAMINA: f32 = 0.05;
const MAX_CORE_FROM_WATER: f32 = 0.5;
const MAX_STAMINA: f32 = 60.0;

/// `currentHitch`, `nextEatTime`, `lastEatTime`, `nextDecayTime`.
#[derive(Debug, Clone)]
pub struct HorseHitch {
    pub trough: Option<Entity>,
    pub next_eat: f32,
    pub last_eat: f32,
    pub next_decay: f32,
}

impl Default for HorseHitch {
    fn default() -> Self {
        Self { trough: None, next_eat: 0.0, last_eat: f32::NEG_INFINITY, next_decay: 0.0 }
    }
}

/// `currentHitch`, `None` once destroyed.
fn current(world: &World, horse: Entity) -> Option<Entity> {
    world.get::<Vehicle>(horse)?.hitch.trough.filter(|&t| world.get_entity(t).is_ok())
}

fn refs(world: &World, trough: Entity) -> [u64; 2] {
    let io = world.get::<Restored>(trough).and_then(|r| r.0.io_entity.as_deref());
    io.map_or([0; 2], |io| [io.generic_ent_ref1.0, io.generic_ent_ref2.0])
}

fn set_ref(world: &mut World, trough: Entity, spot: usize, id: u64) {
    let Some(mut r) = world.get_mut::<Restored>(trough) else { return };
    let io = r.0.io_entity.get_or_insert_default();
    *if spot == 0 { &mut io.generic_ent_ref1 } else { &mut io.generic_ent_ref2 } = NetworkableId(id);
}

/// `hitchableEntRef.Get`: gone once its entity is.
fn occupant(world: &World, trough: Entity, spot: usize) -> Option<Entity> {
    let id = refs(world, trough)[spot];
    world.resource::<NetIndex>().0.get(&NetId(id)).copied().filter(|_| id != 0)
}

fn spot_pose(world: &mut World, trough: Entity, spot: usize) -> Option<(Vec3, Quat)> {
    let prefab = world.get::<crate::entity::Networkable>(trough)?.prefab_id;
    let name = ctx::pooled(world, SPOTS[spot]);
    let local = crate::truth::bones::get(world).0.get(&prefab)?.by_id.get(&name)?.1;
    let (pos, rot) = world_frame(world, trough);
    let chain = [transform::local(pos, rot), transform::local(local.pos, local.rot)];
    Some((transform::world_position(&chain), transform::world_rotation(&chain)))
}

/// port: HitchTrough.GetClosestSpot — among the free ones (`includeOccupied`: no caller).
#[crate::probe::hit]
fn get_closest_spot(world: &mut World, trough: Entity, at: Vec3, max_radius: Option<f32>) -> Option<usize> {
    let (mut best, mut found) = (10000.0, None);
    for spot in 0..SPOTS.len() {
        let Some((pos, _)) = spot_pose(world, trough, spot) else { continue };
        let d = u::distance_v(at, pos);
        if d < best && max_radius.is_none_or(|r| d <= r) && occupant(world, trough, spot).is_none() {
            (best, found) = (d, Some(spot));
        }
    }
    found
}

/// port: RidableHorse.TryToHitch
#[crate::probe::hit]
pub fn try_to_hitch(world: &mut World, horse: Entity) {
    let (pos, rot) = world_frame(world, horse);
    let mut hits = Vec::new();
    overlap_sphere(world, pos, REACH, &mut hits, DEPLOYED, TriggerInteraction::Ignore);
    let mut troughs: Vec<Entity> = Vec::new();
    for h in hits {
        let owner = world.get_resource::<crate::physics::Physics>().and_then(|p| p.world.describe(h)).map_or(0, |d| d.1);
        if let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(owner))
            && ctx::is(world, e, "HitchTrough")
            && !troughs.contains(&e)
        {
            troughs.push(e);
        }
    }
    let forward = u::rotate(rot, v3(0.0, 0.0, 1.0));
    for t in troughs {
        let at = world_frame(world, t).0;
        let dir = u::normalized_v(v3(at.x - pos.x, 0.0, at.z - pos.z));
        if u::dot_v(dir, forward) < 0.4 || get_closest_spot(world, t, pos, Some(1.0)).is_none() {
            continue;
        }
        if attempt_to_hitch(world, t, horse, None) {
            break;
        }
    }
}

/// port: HitchTrough.AttemptToHitch
#[crate::probe::hit]
fn attempt_to_hitch(world: &mut World, trough: Entity, horse: Entity, spot: Option<usize>) -> bool {
    let at = world_frame(world, horse).0;
    let Some(spot) = spot.or_else(|| get_closest_spot(world, trough, at, None)) else { return false };
    set_ref(world, trough, spot, ctx::net_id(world, horse));
    set_hitch(world, horse, Some((trough, spot)));
    true
}

/// port: RidableHorse.SetHitch
#[crate::probe::hit]
fn set_hitch(world: &mut World, horse: Entity, to: Option<(Entity, usize)>) {
    if let Some(mut v) = world.get_mut::<Vehicle>(horse) {
        v.hitch.trough = to.map(|t| t.0);
    }
    flags::set(world, horse, RESERVED3, to.is_some());
    let Some((trough, spot)) = to else { return };
    if let Some((pos, rot)) = spot_pose(world, trough, spot) {
        crate::entity::hierarchy_port::set_server_rotation(world, horse, rot);
        crate::entity::root_pose::assign_position(world, horse, pos);
    }
    super::boat_load::dismount_all_players(world, horse);
}

/// port: RidableHorse.TryLeaveHitch
#[crate::probe::hit]
pub fn try_leave_hitch(world: &mut World, horse: Entity) {
    if let Some(trough) = current(world, horse) {
        un_hitch(world, trough, horse);
    }
}

/// port: HitchTrough.UnHitch
#[crate::probe::hit]
fn un_hitch(world: &mut World, trough: Entity, horse: Entity) {
    for spot in 0..SPOTS.len() {
        if occupant(world, trough, spot) == Some(horse) {
            set_ref(world, trough, spot, 0);
            set_hitch(world, horse, None);
        }
    }
}

/// HitchTrough.DestroyShared's `UnHitchAll`.
pub fn on_kill(world: &mut World, trough: Entity) {
    if !ctx::is(world, trough, "HitchTrough") {
        return;
    }
    for spot in 0..SPOTS.len() {
        if let Some(horse) = occupant(world, trough, spot) {
            un_hitch(world, trough, horse);
        }
    }
}

/// HitchTrough.PostServerLoad's hitching, after its water storage.
pub fn post_server_load(world: &mut World, trough: Entity) {
    for spot in 0..SPOTS.len() {
        if let Some(horse) = occupant(world, trough, spot).filter(|&h| ctx::is(world, h, "RidableHorse")) {
            attempt_to_hitch(world, trough, horse, Some(spot));
        }
    }
}

/// RidableHorse.PlayerDismounted's end: hitched once nobody is on it.
pub fn player_dismounted(world: &mut World, seat: Entity) {
    let Some(horse) = super::vehicle_of(world, seat).filter(|&h| ctx::is(world, h, "RidableHorse")) else { return };
    let mounted = super::base_vehicle::all_mount_points(world, horse).into_iter().any(|(s, _)| super::mount::mounted_on(world, s).is_some());
    if !mounted {
        try_to_hitch(world, horse);
    }
}

/// RidableHorse.ServerFlagsChanged's hitch part.
/// Gotcha: vanilla wants the flag in both old and new, so hitching starts no meal: the next flag change does.
pub fn flags_changed(world: &mut World, horse: Entity, old: i32, new: i32) {
    if old == new || old & new & RESERVED3 == 0 || !ctx::is(world, horse, "RidableHorse") || !world.contains_resource::<InvokeHandler>() {
        return;
    }
    let delay = crate::rand::unpinned_range(world, "RidableHorse.ServerFlagsChanged", 1.0, 2.0);
    invoke_randomized(world, horse, EAT, delay, 2.0, 0.0);
}

fn if_type(food: &[ConsumableEffect], kind: &str) -> f32 {
    food.iter().find(|x| x.kind == kind).map_or(0.0, |x| x.amount)
}

/// port: HitchTrough.GetFoodItem — its uid, amount and `ItemModConsumable` effects.
#[crate::probe::hit]
fn get_food_item(world: &World, trough: Entity) -> Option<(u64, i32, Vec<ConsumableEffect>)> {
    let defs = world.resource::<ItemDefinitions>();
    world.get::<LootInventory>(trough)?.0.items.iter().find_map(|i| {
        let food = defs.get(i.itemid).filter(|d| d.category == "Food")?.consumable.as_deref()?;
        Some((i.uid, i.amount, food.to_vec()))
    })
}

/// `GetMaxStaminaFraction`
fn max_stamina_fraction(world: &World, horse: Entity) -> Option<f32> {
    Some(mathf::inverse_lerp(0.0, MAX_STAMINA, world.get::<Engine>(horse)?.0.horse.max_stamina))
}

/// port: RidableHorse.EatFromHitch
#[crate::probe::hit]
pub fn eat_from_hitch(world: &mut World, horse: Entity) {
    let Some(trough) = current(world, horse) else { return cancel_invoke(world, horse, EAT) };
    let now = crate::determinism::start::time(world);
    let (Some(full), Some(next)) = (max_stamina_fraction(world, horse), world.get::<Vehicle>(horse).map(|v| v.hitch.next_eat)) else { return };
    if now < next || (full >= 1.0 && crate::combat::health_port::health_fraction(world, horse) >= 1.0) {
        return;
    }
    let Some((uid, _, food)) = get_food_item(world, trough).filter(|f| f.1 > 0) else { return };
    add_decay_delay(world, horse, now, if_type(&food, "Calories") * CALORIES_TO_DECAY_SECONDS);
    replenish_from_food(world, horse, now, &food);
    super::engine::torpedo::use_storage_item(world, trough, uid);
    let wait = crate::rand::unpinned_range(world, "RidableHorse.EatFromHitch", 2.0, 3.0);
    let full = max_stamina_fraction(world, horse).unwrap_or_default();
    if let Some(mut v) = world.get_mut::<Vehicle>(horse) {
        v.hitch.next_eat = now + wait + mathf::inverse_lerp(0.5, 1.0, full) * 4.0;
    }
}

/// port: RidableHorse.AddDecayDelay
#[crate::probe::hit]
fn add_decay_delay(world: &mut World, horse: Entity, now: f32, time: f32) {
    let Some(mut v) = world.get_mut::<Vehicle>(horse) else { return };
    if v.hitch.next_decay < now {
        v.hitch.next_decay = now + 5.0;
    }
    v.hitch.next_decay += time;
}

fn replenish_from_food(world: &mut World, horse: Entity, now: f32, food: &[ConsumableEffect]) {
    if let Some(mut v) = world.get_mut::<Vehicle>(horse) {
        v.hitch.last_eat = now;
    }
    replenish_stamina_core(world, horse, if_type(food, "Calories"), if_type(food, "Hydration"));
    let health = if_type(food, "Health") + if_type(food, "HealthOverTime");
    crate::metabolism::update::heal(world, horse, health * 4.0);
    ctx::rpc_group(world, horse, "CLIENT_HorseEat", Default::default());
}

/// port: RidableHorse.ReplenishStaminaCore
#[crate::probe::hit]
fn replenish_stamina_core(world: &mut World, horse: Entity, calories: f32, hydration: f32) {
    let Some(mut en) = world.get_mut::<Engine>(horse) else { return };
    let h = &mut en.0.horse;
    let water = mathf::min(MAX_CORE_FROM_WATER - h.max_stamina, hydration * HYDRATION_TO_STAMINA);
    let gain = calories * CALORIE_TO_STAMINA + if water < 0.0 { 0.0 } else { water };
    h.max_stamina = mathf::clamp(h.max_stamina + gain, 0.0, MAX_STAMINA);
    h.stamina = mathf::clamp(h.stamina + gain, 0.0, h.max_stamina);
}
