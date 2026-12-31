//! The vector bench's side of the coaling tower and the barricades: their fields, a wagon's load and a train's shunt by
//! vanilla name, and the calls whose results or arguments the generated invokers can't take.

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::{Vec3, v3};
use serde_json::Value;

use super::Engine;
use super::coaling_tower::{self, Status, tower, tower_mut};
use super::train_invoke::{Out, arg, cars_of, entity_arg, on_this};
use super::train_sets::set_of;
use super::train_shunt::{self, Shunt};
use super::train_tick::{self, set_mut};
use super::{coaling_bounds, coaling_unload, wagon_loot};
use crate::entity::saved::Restored;
use crate::probe::V;
use crate::truth::train_hits::CarHit;
use crate::truth::trains::TrainTracks;
use crate::vector::answers::put_out;
use crate::vector::{FromValue, Leaf, Vector, host};

macro_rules! field {
    ($path:expr, $read:expr, $set:expr) => {
        crate::probe::inventory::submit! { crate::watch::Field { path: $path, read: $read, set: $set } }
    };
}

fn on_tower<T: Leaf>(w: &mut World, e: Entity, v: &Value, put: impl FnOnce(&mut coaling_tower::Tower, T)) -> Result<(), String> {
    let x = T::from_json(v, w)?;
    put(tower_mut(w, e).ok_or("no coaling tower")?, x);
    Ok(())
}

/// An `EntityRef`'s `uid`: 0 for none.
fn uid(w: &World, e: Option<Entity>) -> V {
    e.map_or(V::Int(0), |e| V::ent(w, e))
}

fn set_active(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let none = v.as_u64() == Some(0);
    on_tower(w, e, if none { &Value::Null } else { v }, |t, x| t.active = x)
}
field!("activeTrainCarRef.uid", |w, e| tower(w, e).map(|t| uid(w, t.active)), Some(set_active));
field!("activeUnloadableRef.uid", |w, e| tower(w, e).map(|_| uid(w, coaling_tower::get_active_unloadable(w, e))), None);
field!("tcUnloadingNow", |w, e| tower(w, e).map(|t| t.unloading.to_v(w)), Some(|w, e, v| on_tower(w, e, v, |t, x| t.unloading = x)));
field!("LootTypeIndex.Value", |w, e| tower(w, e).map(|t| t.loot_type_index.to_v(w)), Some(|w, e, v| on_tower(w, e, v, |t, x| t.loot_type_index = x)));

fn set_prev_percent(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let x = f32::from_json(v, w)?;
    w.get_resource_mut::<TrainTracks>().ok_or("no truth trains")?.into_inner().live.percent_full.insert(e, x);
    Ok(())
}
field!("prevPercentFull", |w, e| w.get_resource::<TrainTracks>()?.live.percent_full.get(&e).map(|&p| V::F32(p)), Some(set_prev_percent));

fn set_loot_type(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let x = i32::from_json(v, w)?;
    let mut rec = w.get::<Restored>(e).map(|r| r.0.clone()).unwrap_or_default();
    rec.base_train.get_or_insert_default().loot_type_index = x;
    w.entity_mut(e).insert(Restored(rec));
    Ok(())
}
field!("lootTypeIndex", |w, e| set_of(w, e).and_then(|_| wagon_loot::loot_type_index(w, e)).map(|i| V::Int(i.into())), Some(set_loot_type));

fn set_throttle(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let x = i32::from_json(v, w)?;
    set_of(w, e).ok_or("no train car")?;
    w.get_mut::<Engine>(e).ok_or("no engine")?.0.train.throttle = x;
    Ok(())
}
field!("CurThrottleSetting", |w, e| set_of(w, e).and_then(|_| w.get::<Engine>(e)).map(|en| V::Int(i64::from(en.0.train.throttle))), Some(set_throttle));

fn hit_field(w: &World, e: Entity, f: fn(&CarHit) -> f32) -> Option<V> {
    set_of(w, e).and_then(|_| super::train_hit::hit_fields(w, e)).map(|h| V::F32(f(&h)))
}
field!("collisionDamageDivide", |w, e| hit_field(w, e, |h| h.damage_divide), None);
field!("derailCollisionForce", |w, e| hit_field(w, e, |h| h.derail_force), None);

/// `hitTrain` and `hitTrainTrigger` of a barricade; `HittableByTrains` is its first component.
fn hit_by(w: &World, e: Entity) -> Option<Option<(Entity, bool)>> {
    super::train_barricade::fields(w, e)?;
    Some(w.get_resource::<TrainTracks>()?.live.hit_by.get(&e).copied())
}

/// Where the trigger's end is not recorded it is the front one.
fn set_hit_train(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let train = Option::<Entity>::from_json(v, w)?;
    let hits = &mut w.resource_mut::<TrainTracks>().into_inner().live.hit_by;
    match train {
        Some(t) => hits.insert(e, (t, true)),
        None => hits.remove(&e),
    };
    Ok(())
}
field!("_components.0.hitTrain", |w, e| hit_by(w, e).map(|h| h.map(|h| h.0).to_v(w)), Some(set_hit_train));

/// `TriggerTrainCollisions.Location`: 0 the front.
fn set_hit_end(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    if let (Some(at), Some(h)) = (v.as_i64(),w.resource_mut::<TrainTracks>().into_inner().live.hit_by.get_mut(&e)) {
        h.1 = at == 0;
    }
    Ok(())
}
field!("_components.0.hitTrainTrigger.location", |w, e| hit_by(w, e).map(|h| h.map_or(V::Null, |h| V::Int((!h.1).into()))), Some(set_hit_end));

/// `unloaderPos` is not recorded.
fn set_lined_up(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    if v.is_null() {
        // `completeTrain` itself is null
        let live = &mut w.resource_mut::<TrainTracks>().into_inner().live;
        if let Some(c) = live.cars.get_mut(&e) {
            let id = std::mem::take(&mut c.set);
            live.sets.remove(&id);
        }
        return Ok(());
    }
    let i = i32::from_json(v, w)?;
    set_mut(w, e).ok_or("no complete train")?.lined_up = usize::try_from(i).ok().map(|i| (i, Vec3::ZERO));
    Ok(())
}

/// Null for a car without a `completeTrain`.
fn of_train(w: &World, e: Entity, read: impl FnOnce(&super::train_sets::Set) -> V) -> Option<V> {
    super::train_sets::car(w, e)?;
    Some(set_of(w, e).map_or(V::Null, read))
}
field!(
    "completeTrain.LinedUpToUnload",
    |w, e| of_train(w, e, |s| V::Int(s.lined_up.and_then(|u| i64::try_from(u.0).ok()).unwrap_or(-1))),
    Some(set_lined_up)
);

fn set_primary(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let primary = Option::<Entity>::from_json(v, w)?;
    if let Some(s) = set_mut(w, e) {
        s.primary = primary;
    }
    Ok(())
}
field!("completeTrain.PrimaryTrainCar", |w, e| of_train(w, e, |s| s.primary.map_or(V::Null, |p| V::ent(w, p))), Some(set_primary));
field!("LinedUpToUnload", |w, e| set_of(w, e).map(|_| V::Bool(crate::base::flags::has(w, e, crate::base::flags::RESERVED4))), None);

fn shunt(w: &World, e: Entity) -> Option<Shunt> {
    set_of(w, e)?.shunt
}

/// `shuntEndCallback` is not recorded: the vector's own tower, else none (the car stands in, whose `ShuntEnded` does nothing).
fn set_shunting(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    if !bool::from_json(v, w)? {
        set_mut(w, e).ok_or("no complete train")?.shunt = None;
        return Ok(());
    }
    let tower = w.resource::<TrainTracks>().live.towers.first().map_or(e, |t| t.0);
    let shunt = Shunt { direction: Vec3::ZERO, distance: 0.0, target: e, tower, since: 0.0, from: Vec3::ZERO };
    set_mut(w, e).ok_or("no complete train")?.shunt = Some(shunt);
    Ok(())
}
field!("completeTrain.isShunting", |w, e| set_of(w, e).map(|s| V::Bool(s.shunt.is_some())), Some(set_shunting));

/// What the last shunt left behind means nothing once it is over: neither set nor claimed then.
fn on_shunt<T>(w: &mut World, e: Entity, x: Option<T>, put: impl FnOnce(&mut Shunt, T)) -> Result<(), String> {
    if let Some(s) = set_mut(w, e).and_then(|s| s.shunt.as_mut()) {
        put(s, x.ok_or("shunt: not decoded")?);
    }
    Ok(())
}

fn vec2(v: &Value) -> Option<Vec3> {
    let at = |i: usize| f32::from_value(v.get(i)?);
    Some(v3(at(0)?, at(1)?, 0.0))
}

field!("completeTrain.shuntDirection", |w, e| shunt(w, e).map(|s| V::from(s.direction)), Some(|w, e, v| on_shunt(w, e, Vec3::from_value(v), |s, x| s.direction = x)));
field!("completeTrain.shuntDistance", |w, e| shunt(w, e).map(|s| V::F32(s.distance)), Some(|w, e, v| on_shunt(w, e, f32::from_value(v), |s, x| s.distance = x)));
field!("completeTrain.shuntStartPos2D", |w, e| shunt(w, e).map(|s| V::Floats(vec![s.from.x, s.from.y])), Some(|w, e, v| on_shunt(w, e, vec2(v), |s, x| s.from = x)));
field!("completeTrain.timeSinceShuntStart", |w, e| shunt(w, e).map(|s| V::F32(s.since)), Some(|w, e, v| on_shunt(w, e, f32::from_value(v), |s, x| s.since = x)));

fn set_target(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let to = Option::<Entity>::from_json(v, w)?;
    on_shunt(w, e, to, |s, x| s.target = x)
}
field!("completeTrain.shuntTarget", |w, e| shunt(w, e).map(|s| V::ent(w, s.target)), Some(set_target));

impl FromValue for Status {
    fn from_value(v: &Value) -> Option<Self> {
        let i = v.as_u64()?;
        Self::ALL.into_iter().find(|&s| s as u64 == i)
    }
}

/// Vanilla's `bool` and its `out attemptStatus`.
fn attempt(r: Result<(), Status>) -> Value {
    put_out("attemptStatus",V::Int(r.err().unwrap_or(Status::NoError) as i64));
    V::Bool(r.is_ok()).json()
}

fn try_shunt_train(w: &mut World, v: &Vector) -> Out {
    let (e, next) = (host(w, v)?, arg(v, "next")?);
    Ok(Some(attempt(coaling_tower::try_shunt_train(w, e, next))))
}

fn try_unload_active_wagon(w: &mut World, v: &Vector) -> Out {
    let e = host(w, v)?;
    Ok(Some(attempt(coaling_unload::try_unload_active_wagon(w, e))))
}

/// Its `lootOption` is not recorded.
fn try_get_loot_type(w: &mut World, v: &Vector) -> Out {
    let e = host(w, v)?;
    Ok(Some(V::Bool(wagon_loot::try_get_loot_type(w, e).is_some()).json()))
}

fn end_empty_process(w: &mut World, v: &Vector) -> Out {
    let e = host(w, v)?;
    coaling_unload::end_empty_process(w, e, arg(v, "status")?);
    Ok(None)
}

fn shunt_ended(w: &mut World, v: &Vector) -> Out {
    let e = host(w, v)?;
    coaling_tower::shunt_ended(w, e, arg(v, "status")?);
    Ok(None)
}

fn is_lined_up_to_unload(w: &mut World, v: &Vector) -> Out {
    let e = host(w, v)?;
    let b = v.args.get("unloaderBounds").ok_or("unloaderBounds not recorded")?;
    let end = |k: &str| b.get(k).and_then(Vec3::from_value).ok_or_else(|| format!("unloaderBounds.{k}: not decoded"));
    Ok(Some(V::Bool(coaling_bounds::is_lined_up_to_unload(w, e, (end("min")?, end("max")?))).json()))
}

fn try_shunt_car_to(w: &mut World, v: &Vector) -> Out {
    let (direction, distance, target) = (arg(v, "shuntDirection")?, arg(v, "shuntDistance")?, entity_arg(w, v, "shuntTarget")?);
    on_this(w, v, |w, e| {
        // the callback's tower is not recorded, and nothing here asks for it
        let shunt = Shunt { direction, distance, target, tower: target, since: 0.0, from: Vec3::ZERO };
        let r = train_shunt::try_shunt_car_to(w, e, shunt);
        put_out("status", V::Int(r.err().unwrap_or(Status::NoError) as i64));
        Ok(V::Bool(r.is_ok()))
    })
}

fn end_shunting(w: &mut World, v: &Vector) -> Out {
    let status = arg(v, "status")?;
    on_this(w, v, |w, e| {
        train_shunt::end_shunting(w, e, status);
        Ok(V::Null)
    })
}

fn check_lined_up_to_unload(w: &mut World, v: &Vector) -> Out {
    on_this(w, v, |w, e| {
        let cars = cars_of(w, e)?;
        let under = train_shunt::check_lined_up_to_unload(w, &cars);
        put_out("unloaderPos", V::from(under.map_or(Vec3::ZERO, |u| u.1)));
        Ok(V::Int(under.and_then(|u| i64::try_from(u.0).ok()).unwrap_or(-1)))
    })
}

fn has_any_collisions(w: &mut World, v: &Vector) -> Out {
    on_this(w, v, |w, e| {
        let ends = train_tick::ends(w, &cars_of(w, e)?);
        Ok(V::Bool(train_tick::has_any_collisions(w, &ends)))
    })
}

super::train_invoke::invokers! {
    false "CoalingTower.TryShuntTrain" => try_shunt_train;
    false "CoalingTower.TryUnloadActiveWagon" => try_unload_active_wagon;
    false "CoalingTower.EndEmptyProcess" => end_empty_process;
    false "CoalingTower.ShuntEnded" => shunt_ended;
    false "TrainCarUnloadable.TryGetLootType" => try_get_loot_type;
    false "TrainCarUnloadable.IsLinedUpToUnload"=> is_lined_up_to_unload;
    true "CompleteTrain.TryShuntCarTo" => try_shunt_car_to;
    true "CompleteTrain.EndShunting" => end_shunting;
    true "CompleteTrain.CheckLinedUpToUnload" => check_lined_up_to_unload;
    true "CompleteTrain.HasAnyCollisions" => has_any_collisions;
}
