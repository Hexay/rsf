//! What a meal or a medical tool does to a horse: stamina, health, `HorseModifiers` and dung. The modifiers and the
//! dung counters are in `Vehicle.hitch`; the gallop bonus the model reads is `Horse::gallop_mod`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, v3};
use rsf_proto::generated::protobuf::HorseModifiers;
use rsf_vehicle::horse_body::{Dung, HORSE_DUNG_PRODUCTION_BOOST, HORSE_GALLOP_SPEED, horse_update_dung};

use super::Vehicle;
use super::engine::Engine;
use crate::deployable::ctx;
use crate::entity::bounds::world_frame;
use crate::math::mathf;
use crate::math::unity::{builtins, transform};
use crate::modifiers::{ModifierDef, PlayerModifiers};
use crate::truth::consume::ConsumableEffect;
use crate::truth::horse::HorseBreeds;
use crate::truth::{ItemDefinitions, Prefabs};

/// The horse prefab's `calorieToStaminaRatio`, `hydrationToStaminaRatio`, `maxStaminaCoreFromWater`, `maxStamina`,
/// `healingMultiplier`, `staminaReplenishAmount`, `prohibitedMedicalItems` (entities.json).
const CALORIE_TO_STAMINA: f32 = 0.075;
const HYDRATION_TO_STAMINA: f32 = 0.05;
const MAX_CORE_FROM_WATER: f32 = 0.5;
pub(super) const MAX_STAMINA: f32 = 60.0;
const HEALING_MULTIPLIER: f32 = 4.0;
const STAMINA_REPLENISH: f32 = 2.0;
const PROHIBITED_MEDICAL: &str = "bandage";
const DUNG_ITEM: &str = "horsedung";
const DO_DUNG: &str = "RidableHorse.DoDung";

/// `modifiers`, `pendingDungCalories`, `dungProduction`, `foodTrigger.entityContents`'s food (`horse_food`).
#[derive(Debug, Clone, Default)]
pub struct HorseMeals {
    pub modifiers: PlayerModifiers,
    pub dung_calories: f32,
    pub dung: f32,
    pub food: Vec<u64>,
}

pub(super) fn if_type(food: &[ConsumableEffect], kind: &str) -> f32 {
    food.iter().find(|x| x.kind == kind).map_or(0.0, |x| x.amount)
}

/// port: RidableHorse.ReplenishFromFood
#[crate::probe::hit]
pub fn replenish_from_food(world: &mut World, horse: Entity, now: f32, food: &[ConsumableEffect], modifiers: &[ModifierDef]) {
    add_modifiers(world, horse, modifiers);
    if let Some(mut v) = world.get_mut::<Vehicle>(horse) {
        v.hitch.last_eat = now;
        v.hitch.meals.dung_calories += if_type(food, "Calories");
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

/// `HorseModifiers.Add`: sent by the next fixed step (`SendNetworkUpdateIfDirty`).
fn add_modifiers(world: &mut World, horse: Entity, defs: &[ModifierDef]) {
    let Some(mut v) = world.get_mut::<Vehicle>(horse) else { return };
    let m = &mut v.hitch.meals.modifiers;
    m.add_horse_defs(defs);
    let (gallop, dirty) = (m.get_value(HORSE_GALLOP_SPEED, 0.0), m.take_dirty());
    show(world, horse, gallop, dirty);
}

fn show(world: &mut World, horse: Entity, gallop: f32, dirty: bool) {
    if let Some(mut en) = world.get_mut::<Engine>(horse) {
        en.0.horse.gallop_mod = gallop;
        en.0.horse.modifiers_dirty |= dirty;
    }
}

/// `modifiers.ServerUpdate` of the fixed step: the gallop bonus from here on and whether they changed.
pub fn update_modifiers(world: &mut World, horse: Entity) -> Option<(f32, bool)> {
    let alive = !crate::combat::health_port::is_dead(world, horse);
    let mut m = std::mem::take(&mut world.get_mut::<Vehicle>(horse)?.bypass_change_detection().hitch.meals.modifiers);
    crate::modifiers::tick::update_horse(world, &mut m, alive);
    let shown = (m.get_value(HORSE_GALLOP_SPEED, 0.0), m.take_dirty());
    world.get_mut::<Vehicle>(horse)?.bypass_change_detection().hitch.meals.modifiers = m;
    Some(shown)
}

/// `UpdateDung(fixedDeltaTime)` and its `DoDung`.
pub fn update_dung(world: &mut World, horse: Entity, dt: f32) {
    let Some(mut v) = world.get_mut::<Vehicle>(horse) else { return };
    let meals = &mut v.bypass_change_detection().hitch.meals;
    let mut d = Dung {
        pending_calories: meals.dung_calories,
        production: meals.dung,
        has_item: true,
        time_scale: 1.0,
        calories_to_digest_per_hour: 10.0,
        produced_per_calorie: 0.2,
    };
    let due = horse_update_dung(&mut d, dt, meals.modifiers.get_value(HORSE_DUNG_PRODUCTION_BOOST, 1.0));
    (meals.dung_calories, meals.dung) = (d.pending_calories, d.production);
    if due {
        do_dung(world, horse);
    }
}

/// port: RidableHorse.DoDung
#[crate::probe::hit]
fn do_dung(world: &mut World, horse: Entity) {
    if let Some(mut v) = world.get_mut::<Vehicle>(horse) {
        v.hitch.meals.dung -= 1.0;
    }
    let mut range = |min: f32, max: f32| crate::rand::range(world, DO_DUNG, min, max);
    let (x, y, z) = (range(-180.0, 180.0), range(-180.0, 180.0), range(-180.0, 180.0));
    let velocity = v3(range(-0.5, 0.5), range(-1.0, -3.0), range(-0.5, 0.5));
    let Some(id) = world.resource::<ItemDefinitions>().by_name(DUNG_ITEM).map(|d| d.itemid) else { return };
    let Some(mut item) = crate::item_create::create(world, id, 1) else { return };
    let breed = world.get::<Engine>(horse).map_or(-1, |e| e.0.horse.breed);
    let name = world.get_resource::<HorseBreeds>().and_then(|b| b.name(breed)).unwrap_or_default().to_owned();
    item.set_ownership(&name, "ownership.pooped");
    let Some((point, turn)) = dung_spawn_point(world, horse) else { return };
    let (pos, rot) = world_frame(world, horse);
    let at = transform::world_position(&[transform::local(pos, rot), transform::local(point, turn)]);
    let [ox, oy, oz] = crate::rand::inside_unit_sphere(world, DO_DUNG);
    let at = v3(at.x + ox * 0.1, at.y + oy * 0.1, at.z + oz * 0.1);
    crate::entity::world_item::drop_turned(world, item, at.into(), velocity, Some(builtins::euler3(x, y, z)));
}

fn dung_spawn_point(world: &World, horse: Entity) -> Option<(rsf_physics::Vec3, Quat)> {
    let prefab = world.get::<crate::entity::Networkable>(horse)?.prefab_id;
    let p = world.resource::<Prefabs>().field_poses.get(prefab, "dungSpawnPoint")?;
    Some((p.position, p.rotation))
}

/// port: RidableHorse.IMedicalToolTarget.IsValidMedicalToolItem — `false` for anything but a horse.
#[crate::probe::hit]
pub fn is_valid_medical_tool_item(world: &World, e: Entity, itemid: i32) -> bool {
    ctx::is(world, e, "RidableHorse")
        && world.resource::<ItemDefinitions>().get(itemid).is_some_and(|d| d.shortname != PROHIBITED_MEDICAL)
}

/// port: RidableHorse.IMedicalToolTarget.OnMedicalToolApplied
#[crate::probe::hit]
pub fn on_medical_tool_applied(world: &mut World, horse: Entity, effects: &[ConsumableEffect], modifiers: &[ModifierDef]) {
    for e in effects.iter().filter(|e| e.kind == "Health") {
        crate::metabolism::update::heal(world, horse, e.amount * HEALING_MULTIPLIER);
        super::engine::with_engine(world, horse, |env, v| rsf_vehicle::horse::replenish_stamina(env, v, STAMINA_REPLENISH));
    }
    add_modifiers(world, horse, modifiers);
}

/// `HorseModifiers.ServerInit`, then a saved horse's `Load`.
pub fn start(world: &mut World, horse: Entity, saved: Option<&HorseModifiers>) {
    let mut m = PlayerModifiers::default();
    crate::modifiers::tick::start_horse(world, &mut m);
    if let Some(p) = saved {
        m.load(&p.modifiers, true, false);
    }
    let gallop = m.get_value(HORSE_GALLOP_SPEED, 0.0);
    m.take_dirty();
    if let Some(mut v) = world.get_mut::<Vehicle>(horse) {
        v.hitch.meals.modifiers = m;
    }
    show(world, horse, gallop, false);
}

/// port: HorseModifiers.Save
#[crate::probe::hit]
pub fn save(world: &World, horse: Entity, for_disk: bool) -> HorseModifiers {
    let modifiers = world.get::<Vehicle>(horse).map_or_else(Vec::new, |v| crate::modifiers::save::save_of(&v.hitch.meals.modifiers, for_disk).modifiers);
    HorseModifiers { modifiers }
}
