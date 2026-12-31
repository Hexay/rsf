//! A `TrainCar`'s fields by vanilla name (the vector bench's pre and post): its own, its `completeTrain`'s, its couplings'
//! and what its two collision triggers hold.

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::train_car::BogieYaws;
use super::train_couple;
use super::train_sets::{self, Car, Set, car, car_mut, set_of};
use super::train_signal::TrackUser;
use super::train_tick::set_mut;
use super::train_track;
use crate::entity::Networkable;
use crate::entity::Transform;
use crate::entity::bounds::{StoredRotation, world_frame};
use crate::entity::saved::Restored;
use crate::probe::V;
use crate::truth::trains::{CarDef, TrainTracks};
use crate::vector::Leaf;

use rsf_physics::Vec3;
use rsf_vehicle::train_collide::{EndState, StaticCollision};

macro_rules! field {
    ($path:expr, $read:expr, $set:expr) => {
        crate::probe::inventory::submit! { crate::watch::Field { path: $path, read: $read, set: $set } }
    };
}

fn on_car<T: Leaf>(w: &mut World, e: Entity, v: &Value, put: impl FnOnce(&mut Car, T)) -> Result<(), String> {
    let x = T::from_json(v, w)?;
    put(car_mut(w, e).ok_or("no train car")?, x);
    Ok(())
}

fn on_set<T: Leaf>(w: &mut World, e: Entity, v: &Value, put: impl FnOnce(&mut Set, T)) -> Result<(), String> {
    let x = T::from_json(v, w)?;
    put(set_mut(w, e).ok_or("no complete train")?, x);
    Ok(())
}

macro_rules! car_fields {
    ($($path:literal => |$c:ident| $member:expr;)*) => {$(
        field!($path, |w, e| car(w, e).map(|$c| $member.to_v(w)), Some(|w, e, v| on_car(w, e, v, |$c, x| $member = x)));
    )*};
}

macro_rules! set_fields {
    ($($path:literal => |$s:ident| $member:expr;)*) => {$(
        field!(concat!("completeTrain.", $path), |w, e| set_of(w, e).map(|$s| $member.to_v(w)), Some(|w, e, v| on_set(w, e, v, |$s, x| $member = x)));
    )*};
}

car_fields! {
    "rigidBody.linearDamping" => |c| c.damping;
    "frontAtEndOfLine" => |c| c.track.front_at_end;
    "rearAtEndOfLine" => |c| c.track.rear_at_end;
    "frontCollisionTrigger.trainContents" => |c| c.contents[0].trains;
    "rearCollisionTrigger.trainContents" => |c| c.contents[1].trains;
}

set_fields! {
    "TotalForces" => |s| s.forces;
    "TotalMass" => |s| s.mass;
    "lastMovingTime" => |s| s.last_moving_time;
    "prevTrackSpeed" => |s| s.prev_track_speed;
    "ranUpdateTick" => |s| s.ran;
    "timeSinceLastChange" => |s| s.changed_at;
    "trackSpeed" => |s| s.track_speed;
}

/// `trainCars`: the cars share one `CompleteTrain`, `e`'s.
fn set_cars(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let cars = Vec::<Entity>::from_json(v, w)?;
    if let Some(c) = cars.iter().find(|&&c| car(w, c).is_none()) {
        return Err(format!("completeTrain.trainCars: {c} is no car of ours"));
    }
    train_sets::share(w, e, cars);
    Ok(())
}
field!("completeTrain.trainCars", |w, e| set_of(w, e).map(|s| s.cars.to_v(w)), Some(set_cars));

fn state_of(v: &Value) -> Result<StaticCollision, String> {
    match v.as_i64() {
        Some(0) => Ok(StaticCollision::Free),
        Some(1) => Ok(StaticCollision::StaticColliding),
        Some(2) => Ok(StaticCollision::StayingStill),
        _ => Err(format!("not a StaticCollisionState: {v}")),
    }
}

impl crate::vector::FromValue for StaticCollision {
    fn from_value(v: &Value) -> Option<Self> {
        state_of(v).ok()
    }
}

fn state_v(s: StaticCollision) -> V {
    V::Int(match s {
        StaticCollision::Free => 0,
        StaticCollision::StaticColliding => 1,
        StaticCollision::StayingStill => 2,
    })
}

fn set_state(w: &mut World, e: Entity, v: &Value, front: bool) -> Result<(), String> {
    let state = state_of(v)?;
    let s = set_mut(w, e).ok_or("no complete train")?;
    // `monitoredStaticContent*` is not recorded: the map (0), as `HasAnyStaticContents`
    let monitored = if state == StaticCollision::Free { Vec::new() } else { vec![0] };
    *if front { &mut s.front } else { &mut s.rear } = EndState { state, monitored };
    Ok(())
}
field!("completeTrain.staticCollidingAtFront", |w, e| set_of(w, e).map(|s| state_v(s.front.state)), Some(|w, e, v| set_state(w, e, v, true)));
field!("completeTrain.staticCollidingAtRear", |w, e| set_of(w, e).map(|s| state_v(s.rear.state)), Some(|w, e, v| set_state(w, e, v, false)));

fn statics(w: &World, e: Entity, i: usize) -> Option<V> {
    car(w, e).map(|c| V::Bool(!c.contents[i].statics.is_empty()))
}

fn set_statics(w: &mut World, e: Entity, v: &Value, i: usize) -> Result<(), String> {
    on_car(w, e, v, |c, any: bool| c.contents[i].statics = if any { vec![0] } else { Vec::new() })
}
field!("frontCollisionTrigger.HasAnyStaticContents", |w, e| statics(w, e, 0), Some(|w, e, v| set_statics(w, e, v, 0)));
field!("rearCollisionTrigger.HasAnyStaticContents", |w, e| statics(w, e, 1), Some(|w, e, v| set_statics(w, e, v, 1)));

/// Only an empty list: a `Rigidbody` is recorded without its entity.
fn no_bodies(w: &mut World, e: Entity, v: &Value, i: usize) -> Result<(), String> {
    if v.as_array().is_none_or(|a| !a.is_empty()) {
        return Err("otherRigidbodyContents: a body without its entity".into());
    }
    car_mut(w, e).ok_or("no train car")?.contents[i].bodies.clear();
    Ok(())
}

fn bodies(w: &World, e: Entity, i: usize) -> Option<V> {
    car(w, e).filter(|c| c.contents[i].bodies.is_empty()).map(|_| V::Json(Value::Array(Vec::new())))
}
field!("frontCollisionTrigger.otherRigidbodyContents", |w, e| bodies(w, e, 0), Some(|w, e, v| no_bodies(w, e, v, 0)));
field!("rearCollisionTrigger.otherRigidbodyContents", |w, e| bodies(w, e, 1), Some(|w, e, v| no_bodies(w, e, v, 1)));

fn blocked(w: &World, e: Entity, i: usize) -> Option<V> {
    car(w, e).map(|c| V::F32(c.blocked_at[i].unwrap_or(0.0)))
}
field!("coupling.frontCoupling.timeSinceCouplingBlock", |w, e| blocked(w, e, 0), Some(|w, e, v| on_car(w, e, v, |c, t: f32| c.blocked_at[0] = Some(t))));
field!("coupling.rearCoupling.timeSinceCouplingBlock", |w, e| blocked(w, e, 1), Some(|w, e, v| on_car(w, e, v, |c, t: f32| c.blocked_at[1] = Some(t))));

fn coupled_owner(w: &World, e: Entity, front: bool) -> Option<V> {
    car(w, e).map(|_| train_sets::coupled_to(w, e, front).map(|c| c.0).to_v(w))
}

/// `CoupledTo` as the saved record holds it; every car's `coupledBackwards` in its train follows, as nothing records it.
fn set_coupled(w: &mut World, e: Entity, front: bool, change: impl FnOnce(&mut Option<(Entity, bool)>)) -> Result<(), String> {
    if w.get::<Restored>(e).is_none_or(|r| r.0.base_train.is_none()) {
        let mut rec = w.get::<Restored>(e).map(|r| r.0.clone()).unwrap_or_default();
        rec.base_train = Some(Default::default());
        w.entity_mut(e).insert(Restored(rec));
    }
    let mut to = train_sets::coupled_to(w, e, front);
    change(&mut to);
    train_couple::write(w, e, front, to);
    train_sets::face(w, e);
    Ok(())
}

fn set_owner(w: &mut World, e: Entity, v: &Value, front: bool) -> Result<(), String> {
    let owner = Option::<Entity>::from_json(v, w)?;
    let recorded = w.get::<Restored>(e).and_then(|r| r.0.base_train.as_deref()).is_some_and(|b| if front { b.front_coupling_to_front } else { b.rear_coupling_to_front });
    // couplings are mutual: not every recording names the end, the other car's own `CoupledTo` does
    let theirs = owner.and_then(|o| [true, false].into_iter().find(|&end| train_sets::coupled_to(w, o, end).is_some_and(|c| c.0 == e)));
    set_coupled(w, e, front, |to| *to = owner.map(|o| (o, theirs.unwrap_or(recorded))))?;
    if let (Some(o), Some(end)) = (owner, theirs) {
        set_coupled(w, o, end, |to| *to = Some((e, front)))?;
    }
    Ok(())
}
field!("coupling.frontCoupling.CoupledTo.owner", |w, e| coupled_owner(w, e, true), Some(|w, e, v| set_owner(w, e, v, true)));
field!("coupling.rearCoupling.CoupledTo.owner", |w, e| coupled_owner(w, e, false), Some(|w, e, v| set_owner(w, e, v, false)));

fn coupled_end(w: &World, e: Entity, front: bool) -> Option<V> {
    car(w, e).map(|_| train_sets::coupled_to(w, e, front).map_or(V::Null, |c| V::Bool(c.1)))
}

/// Which car it is comes with `owner`, which may be set after this: kept in the record until then.
fn set_end(w: &mut World, e: Entity, v: &Value, front: bool) -> Result<(), String> {
    let Some(end) = v.as_bool() else { return if v.is_null() { Ok(()) } else { Err(format!("not a bool: {v}")) } };
    set_coupled(w, e, front, |_| ())?;
    let mut rec = w.get_mut::<Restored>(e).ok_or("no record")?;
    let b = rec.0.base_train.as_deref_mut().ok_or("no baseTrain")?;
    if front { b.front_coupling_to_front = end } else { b.rear_coupling_to_front = end }
    train_sets::face(w, e);
    Ok(())
}
field!("coupling.frontCoupling.CoupledTo.isFrontCoupling", |w, e| coupled_end(w, e, true), Some(|w, e, v| set_end(w, e, v, true)));
field!("coupling.rearCoupling.CoupledTo.isFrontCoupling", |w, e| coupled_end(w, e, false), Some(|w, e, v| set_end(w, e, v, false)));

fn set_dist(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let x = f32::from_json(v, w)?;
    w.get_mut::<TrackUser>(e).ok_or("a car off the track")?.dist = x;
    Ok(())
}
field!("FrontWheelSplineDist", |w, e| w.get::<TrackUser>(e).map(|t| V::F32(t.dist)), Some(set_dist));
fn data_index(w: &World, spline: usize) -> Option<V> {
    let s = w.get_resource::<TrainTracks>()?.splines.get(spline)?;
    i64::try_from(s.data_index).ok().map(V::Int)
}

/// The spline of vanilla's `dataIndex` under a wheel (several share one): an error when none runs there.
fn section(w: &World, e: Entity, v: &Value, bogie: fn(&CarDef) -> Vec3) -> Result<usize, String> {
    let index = v.as_u64().ok_or_else(|| format!("not a dataIndex: {v}"))?;
    let t = w.resource::<TrainTracks>();
    let prefab = w.get::<Networkable>(e).ok_or("no networkable")?.prefab_id;
    let (pos, rot) = world_frame(w, e);
    let at = pos + crate::math::unity::rotate(rot, bogie(t.cars.get(&prefab).ok_or("no car def")?));
    let of = (0..t.splines.len()).filter(|&s| t.splines[s].data_index as u64 == index);
    let near = of.map(|s| (train_track::distance_to(t, s, at, 0.1).0, s)).min_by(|a, b| a.0.total_cmp(&b.0));
    near.filter(|n| n.0 < 1.0).map(|n| n.1).ok_or_else(|| format!("no track of dataIndex {index} under the wheel"))
}

/// Null: the car has found no track yet (inside `ServerInit`).
fn set_front_section(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    if v.is_null() {
        w.entity_mut(e).remove::<TrackUser>();
        return Ok(());
    }
    let s = section(w, e, v, |c| c.front_bogie)?;
    w.get_mut::<TrackUser>(e).ok_or("a car off the track")?.spline = s;
    Ok(())
}

fn set_rear_section(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let s = if v.is_null() { None } else { Some(section(w, e, v, |c| c.rear_bogie)?) };
    car_mut(w, e).ok_or("no train car")?.track.rear_section = s;
    Ok(())
}

fn section_v(w: &World, spline: Option<usize>) -> Option<V> {
    spline.map_or(Some(V::Null), |s| data_index(w, s))
}
field!("_frontTrackSection.dataIndex", |w, e| car(w, e).and_then(|_| section_v(w, w.get::<TrackUser>(e).map(|t| t.spline))), Some(set_front_section));
field!("RearTrackSection.dataIndex", |w, e| car(w, e).and_then(|c| section_v(w, c.track.rear_section)), Some(set_rear_section));

/// `Spawn` turned the car along its track: the recorded rotation again, bit for bit.
fn set_rotation(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let q = <rsf_physics::Quat as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    let euler = crate::math::unity::euler_angles(q).into();
    w.get_mut::<Transform>(e).ok_or("no Transform")?.rotation = euler;
    w.entity_mut(e).insert(StoredRotation { q, euler });
    Ok(())
}

fn local_euler(w: &World, e: Entity) -> Option<V> {
    car(w, e)?;
    w.get::<StoredRotation>(e).map(|s| V::from(crate::math::unity::euler_angles(s.q)))
}
// a car has no parent
field!("transform.localPosition", |w, e| car(w, e).map(|_| V::from(world_frame(w, e).0)), None);
field!("transform.localEulerAngles", local_euler, None);

/// Gotcha: the held quaternion: `world_frame`'s product makes its -0 a +0.
fn rotation(w: &World, e: Entity) -> Option<V> {
    car(w, e)?;
    let euler = w.get::<Transform>(e)?.rotation;
    let held = w.get::<StoredRotation>(e).filter(|s| s.euler == euler).map(|s| s.q);
    Some(V::from(held.unwrap_or_else(|| world_frame(w, e).1)))
}
field!("transform.rotation", rotation, Some(set_rotation));

/// The kinematic body stands where the transform does: held, not set.
fn body_position(w: &World, e: Entity) -> Option<V> {
    car(w, e).map(|_| V::from(world_frame(w, e).0))
}
field!("rigidBody.position", body_position, None);

/// Gotcha: the transform's rotation, but PhysX gives every zero back as +0 (all 261 recorded pairs).
fn body_rotation(w: &World, e: Entity) -> Option<V> {
    let q = car(w, e).map(|_| world_frame(w, e).1)?;
    Some(V::from(rsf_physics::Quat { x: q.x + 0.0, y: q.y + 0.0, z: q.z + 0.0, w: q.w + 0.0 }))
}
field!("rigidBody.rotation", body_rotation, None);
field!("frontCollisionTrigger.owner", |w, e| car(w, e).map(|_| V::ent(w, e)), None);
field!("rearCollisionTrigger.owner", |w, e| car(w, e).map(|_| V::ent(w, e)), None);

/// What a `CompleteTrain`'s own two triggers are: a car's at each end.
fn end_owner(w: &World, e: Entity, i: usize) -> Option<V> {
    set_of(w, e).map(|s| V::ent(w, super::train_tick::ends(w, &s.cars)[i].0))
}
fn end_trains(w: &World, e: Entity, i: usize) -> Option<V> {
    let (c, front) = set_of(w, e).map(|s| super::train_tick::ends(w, &s.cars)[i])?;
    car(w, c).map(|c| c.contents[usize::from(!front)].trains.to_v(w))
}
field!("completeTrain.frontCollisionTrigger.trainContents", |w, e| end_trains(w, e, 0), None);
field!("completeTrain.rearCollisionTrigger.trainContents", |w, e| end_trains(w, e, 1), None);
field!("completeTrain.frontCollisionTrigger.owner",|w, e| end_owner(w, e, 0), None);
field!("completeTrain.rearCollisionTrigger.owner", |w, e| end_owner(w, e, 1), None);

fn set_yaw(w: &mut World, e: Entity, v: &Value, put: fn(&mut BogieYaws, f32)) -> Result<(), String> {
    let x = f32::from_json(v, w)?;
    put(&mut *w.get_mut::<BogieYaws>(e).ok_or("no bogies")?, x);
    Ok(())
}
field!("frontBogieYRot", |w, e| w.get::<BogieYaws>(e).map(|y| V::F32(y.front)), Some(|w, e, v| set_yaw(w, e, v, |y, x| y.front = x)));
field!("rearBogieYRot", |w, e| w.get::<BogieYaws>(e).map(|y| V::F32(y.rear)), Some(|w, e, v| set_yaw(w, e, v, |y, x| y.rear = x)));