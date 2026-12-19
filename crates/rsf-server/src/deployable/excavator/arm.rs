//! `ExcavatorArm`: the yaw swing (`FixedUpdate`), mining on/off and `ProduceResources` into the
//! output piles.

use bevy_ecs::prelude::*;

use super::{Arm, arm_fields};
use crate::base::flags::{ON, RESERVED8};
use crate::deployable::ctx;
use crate::entity::invoke_handler::{self, InvokeHandler};
use crate::loot::LootInventory;
use crate::math::mathf::floor_to_int;

pub const PRODUCE: &str = "ExcavatorArm.ProduceResources";
/// `WorldNotificationConfig.NotificationType.ExcavatorBegunMining`.
const EXCAVATOR_BEGUN_MINING: i32 = 1;

/// port: ExcavatorArm.IsPowered
#[crate::probe::hit]
fn is_powered(world: &World, e: Entity) -> bool {
    ctx::has(world, e, RESERVED8)
}

/// port: ExcavatorArm.IsMining
#[crate::probe::hit]
fn is_mining(world: &World, e: Entity) -> bool {
    ctx::has(world, e, ON)
}

/// port: ExcavatorArm.FixedUpdate — throttle eases to 1 (mining and powered) or 0, the swing
/// advances, the yaw is `Lerp(yaw1, yaw2, (sin + 1) / 2)`.
#[crate::probe::hit]
pub fn fixed_update(world: &mut World, e: Entity, dt: f32) {
    let (Some(mut a), Some(f)) = (world.get::<Arm>(e).cloned(), arm_fields(world, e)) else { return };
    let flag = is_mining(world, e) && is_powered(world, e);
    let num: f32 = if flag { 1.0 } else { 0.0 };
    let rate = (f64::from(dt) * if flag { f64::from(0.333f32) } else { 1.0 }) as f32;
    a.current_turn_throttle = crate::math::mathf::lerp_exact(a.current_turn_throttle, num, rate);
    if (f64::from(num) - f64::from(a.current_turn_throttle)).abs() < f64::from(0.025f32) {
        a.current_turn_throttle = num;
    }
    a.moved_amount = (f64::from(a.moved_amount) + f64::from(dt) * f64::from(f.turn_speed) * f64::from(a.current_turn_throttle)) as f32;
    let sin = (f64::from(a.moved_amount)).sin() as f32;
    let t = ((f64::from(sin) + 1.0) / 2.0) as f32;
    let yaw = crate::math::mathf::lerp_exact(f.yaw1, f.yaw2, t);
    let moved = yaw != a.last_move_yaw;
    a.last_move_yaw = yaw;
    world.entity_mut(e).insert(a);
    if moved {
        set_yaw(world, e, yaw);
    }
}

fn set_yaw(world: &mut World, e: Entity, yaw: f32) {
    let stored = crate::entity::bounds::StoredRotation::new(crate::math::unity::euler(rsf_physics::v3(0.0, yaw, 0.0)));
    if let Some(mut tf) = world.get_mut::<crate::entity::Transform>(e) {
        tf.rotation = stored.euler;
    }
    if let Some(mut t) = world.get_mut::<crate::item_physics::net_position::PositionTick>(e) {
        t.changed = true;
    }
    world.entity_mut(e).insert(stored);
}

/// port: ExcavatorArm.BeginMining — powered only: `On`, `ProduceResources` every tick rate, the
/// `ExcavatorBegunMining` world notification at most once a minute. The server effects are not modelled.
#[crate::probe::hit]
pub fn begin_mining(world: &mut World, e: Entity) {
    if !is_powered(world, e) {
        return;
    }
    ctx::set(world, e, ON, true);
    let rate = arm_fields(world, e).map_or(3.0, |f| f.resource_production_tick_rate);
    if world.contains_resource::<InvokeHandler>() {
        invoke_handler::invoke_randomized(world, e, PRODUCE, rate, rate, 0.0);
    } else {
        ctx::invoke(world, e, super::TIMER, rate);
    }
    let now = ctx::now(world);
    if world.get::<Arm>(e).is_some_and(|a| now > a.next_notification_time) {
        let at = crate::entity::bounds::world_frame(world, e).0;
        crate::events::schedule::send_world_notification(world, EXCAVATOR_BEGUN_MINING, at.into());
        if let Some(mut a) = world.get_mut::<Arm>(e) {
            a.next_notification_time = now + 60.0;
        }
    }
    if let Some(mut a) = world.get_mut::<Arm>(e) {
        a.excavator_start_time = now;
    }
}

/// port: ExcavatorArm.StopMining
#[crate::probe::hit]
pub fn stop_mining(world: &mut World, e: Entity) {
    invoke_handler::cancel_invoke(world, e, PRODUCE);
    ctx::cancel(world, e, super::TIMER);
    ctx::set_local(world, e, ON, false);
    ctx::update(world, e);
}

/// Ours' repeating timer outside lockstep.
pub fn produce_timer(world: &mut World, e: Entity) {
    let rate = arm_fields(world, e).map_or(3.0, |f| f.resource_production_tick_rate);
    ctx::invoke(world, e, super::TIMER, rate);
    produce_resources(world, e);
}

/// port: ExcavatorArm.ProduceResources — the target's share of a full load per tick; every pending
/// amount of at least one per pile pays out the *target's* item to each pile (and loses twice its
/// per-pile count, as vanilla's). A full pile's drop is not modelled: the item is removed.
/// An arm never `Init`ed (spawned at runtime) throws a NullReferenceException on `pendingResources`
/// before any effect each tick, and the repeating invoke carries on: here a no-op.
#[crate::probe::hit]
pub fn produce_resources(world: &mut World, e: Entity) {
    let (Some(mut a), Some(f)) = (world.get::<Arm>(e).cloned(), arm_fields(world, e)) else { return };
    let i = a.resource_mining_index as usize;
    let Some((item, amount)) = f.resources_to_mine.get(i).cloned() else { return };
    let num = (f64::from(f.resource_production_tick_rate) / f64::from(f.time_for_full_resources)) as f32;
    let num2 = (f64::from(amount) * f64::from(num)) as f32;
    let piles = a.output_piles.len() as f32;
    let Some(pending) = a.pending.as_mut() else { return };
    pending[i] = (f64::from(pending[i]) + f64::from(num2)) as f32;
    let itemid = world.resource::<crate::truth::ItemDefinitions>().by_name(&item).map(|d| d.itemid);
    let mut pay = Vec::new();
    for p in pending.iter_mut() {
        if *p < piles {
            continue;
        }
        let n = floor_to_int((f64::from(*p) / f64::from(piles)) as f32);
        *p = (f64::from(*p) - f64::from(n * 2)) as f32;
        pay.push(n);
    }
    let out = a.output_piles.clone();
    world.entity_mut(e).insert(a);
    let Some(itemid) = itemid else { return };
    for n in pay {
        for &pile in &out {
            let Some(item) = crate::item_create::create(world, itemid, n) else { continue };
            let Some(LootInventory(mut c)) = world.entity_mut(pile).take::<LootInventory>() else { continue };
            crate::loot::move_or_remove(world, Some(pile), &mut c, item);
            world.entity_mut(pile).insert(LootInventory(c));
        }
    }
}

/// port: ExcavatorArm.Init — pending amounts per resource, the output piles within 200 m.
#[crate::probe::hit]
pub fn init(world: &mut World, e: Entity) {
    let Some(f) = arm_fields(world, e) else { return };
    let Some(at) = world.get::<crate::entity::Transform>(e).map(|t| t.position) else { return };
    let piles: Vec<Entity> = crate::weapons::explosive::radius::vis_entities(world, at.into(), 200.0, 512)
        .into_iter()
        .filter(|&p| ctx::is(world, p, "ExcavatorOutputPile"))
        .collect();
    if let Some(mut a) = world.get_mut::<Arm>(e) {
        a.pending = Some(vec![0.0; f.resources_to_mine.len()]);
        a.output_piles = piles;
    }
}
