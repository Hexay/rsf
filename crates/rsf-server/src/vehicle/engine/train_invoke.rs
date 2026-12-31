//! The vector bench's calls of the ports whose vanilla `this` has no net id (`CompleteTrain`,
//! `TrainCouplingController`): `this` is put on its first car, and read back from it.

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;
use rsf_unity::arr::arr;
use rsf_vehicle::complete_train_port::{BodyHit, CollisionEnd, handle_rigidbody_collision};
use rsf_vehicle::train_collide::{EndState, StaticCollision};
use serde_json::Value;

use super::train_sets::{self, car, set_of};
use super::train_signal::TrackUser;
use super::{train_barricade, train_couple, train_hit, train_tick};
use crate::entity::bounds::world_frame;
use crate::math::unity as u;
use crate::probe::V;
use crate::truth::trains::TrainTracks;
use crate::vector::{FromValue, Leaf, Vector, fields, items, net_entity, ret_json};

pub(super) type Out = Result<Option<Value>, String>;

pub(super) fn arg<T: FromValue>(v: &Vector, name: &str) -> Result<T, String> {
    v.args.get(name).and_then(T::from_value).ok_or_else(|| format!("arg {name}: missing or not decoded"))
}

pub(super) fn entity_arg(w: &World, v: &Vector, name: &str) -> Result<Entity, String> {
    net_entity(w, v.args.get(name).ok_or_else(|| format!("arg {name} not recorded"))?)?.ok_or_else(|| format!("arg {name}: null"))
}

/// The car `this` lives on and the prefix its fields have there.
fn owner(w: &World, v: &Vector) -> Result<(Entity, &'static str), String> {
    let n = &v.this().ok_or("no this")?.v;
    let (id, prefix) = match n.get("trainCars") {
        Some(cars) => (cars.get(0).ok_or("a train without cars")?, "completeTrain."),
        None => (n.get("owner").ok_or("this: no owner")?, "coupling."),
    };
    let e = net_entity(w, id)?.ok_or("this: null car")?;
    car(w, e).ok_or("this: a car our server does not move")?;
    Ok((e, prefix))
}

/// Sets `this`, runs `f` on its first car, reports `this`.
pub(super) fn on_this(w: &mut World, v: &Vector, f: impl FnOnce(&mut World, Entity) -> Result<V, String>) -> Out {
    let sets_triggers = matches!(v.f.as_str(), "CompleteTrain.ParamsTick" | "CompleteTrain.UpdateTick");
    let (e, prefix) = owner(w, v)?;
    let this = &v.this().ok_or("no this")?.v;
    for (k, val) in this {
        let path = format!("{prefix}{k}");
        if fields::settable(w, e, &path) {
            fields::set(w, e, &path, val)?;
        }
    }
    let ret = f(w, e)?;
    // Gotcha: a train's two triggers are null until its first `ParamsTick`; ours are always its ends
    let unset = |k: &String| !sets_triggers && k.contains("CollisionTrigger.") && this[k].is_null();
    let after = this.keys().filter(|k| !unset(k)).filter_map(|k| Some((k.clone(), fields::read(w, e, &format!("{prefix}{k}"))?))).collect();
    items::put_this(after);
    Ok(ret_json(w, Some(ret)).filter(|r| !r.is_null()))
}

pub(super) fn cars_of(w: &World, e: Entity) -> Result<Vec<Entity>, String> {
    Ok(set_of(w, e).ok_or("no complete train")?.cars.clone())
}

fn apply_collisions_to_track_speed(w: &mut World, v: &Vector) -> Out {
    let (speed, mass, dt) = (arg(v, "trackSpeed")?, arg(v, "totalMass")?, arg(v, "deltaTime")?);
    on_this(w, v, |w, e| {
        let ends = train_tick::ends(w, &cars_of(w, e)?);
        Ok(train_hit::apply_collisions_to_track_speed(w, e, ends, speed, mass, dt).map_or(V::Null, V::F32))
    })
}

fn get_is_coupled_backwards(w: &mut World, v: &Vector) -> Out {
    let of = if v.args.contains_key("trainCar") { Some(entity_arg(w, v, "trainCar")?) } else { None };
    on_this(w, v, |w, e| {
        let cars = cars_of(w, e)?;
        let i = match of {
            Some(c) => cars.iter().position(|&o| o == c).ok_or("trainCar: not in the train")?,
            None => usize::try_from(arg::<i32>(v, "trainCarIndex")?).map_err(|e| e.to_string())?,
        };
        Ok(V::Bool(train_sets::is_coupled_backwards(w, &cars, i)))
    })
}

/// `pushDirection`, `ourForward` and as many trains already asked as vanilla's list holds (it doesn't say which).
fn pushing(v: &Vector) -> Result<(Vec3, Vec3, Vec<u64>), String> {
    let prev = v.args.get("prevTrains").and_then(Value::as_array).ok_or("prevTrains not recorded")?;
    Ok((arg(v, "pushDirection")?, arg(v, "ourForward")?, vec![u64::MAX; prev.len()]))
}

fn own_state(w: &World, e: Entity, (push, fwd): (Vec3, Vec3)) -> StaticCollision {
    let front = u::dot_v(fwd, push) >= 0.0;
    set_of(w, e).map_or(StaticCollision::Free, |s| if front { s.front.state } else { s.rear.state })
}

fn get_total_pushing_forces(w: &mut World, v: &Vector) -> Out {
    let (push, fwd, mut prev) = pushing(v)?;
    on_this(w, v, |w, e| Ok(V::F32(train_hit::total_pushing_forces(w, e, push, fwd, &mut prev).0)))
}

fn get_total_pushing_mass(w: &mut World, v: &Vector) -> Out {
    let (push, fwd, mut prev) = pushing(v)?;
    on_this(w, v, |w, e| {
        let own = train_hit::Own { e, state: own_state(w, e, (push, fwd)) };
        Ok(V::F32(train_hit::total_pushing_mass(w, own, e, push, fwd, &mut prev)))
    })
}

fn get_track_selection(w: &mut World, v: &Vector) -> Out {
    let primary = v.this().and_then(|n| n.v.get("PrimaryTrainCar")).cloned().ok_or("no PrimaryTrainCar")?;
    on_this(w, v, |w, e| {
        let primary = net_entity(w, &primary)?.ok_or("PrimaryTrainCar: null")?;
        Ok(V::Int(i64::from(train_tick::track_selection(w, &cars_of(w, e)?, primary))))
    })
}

fn handle_rigid_body(_: &mut World, v: &Vector) -> Out {
    if arg::<bool>(v, "calcSecondaryForces")? {
        return Err("prevTrackSpeeds not recorded".into());
    }
    let hit = BodyHit {
        at_our_front: arg(v, "atOurFront")?,
        forward: arr(arg::<Vec3>(v, "forwardVector")?),
        our_total_mass: arg(v, "ourTotalMass")?,
        velocity: arr(arg::<Vec3>(v, "theirVelocity")?),
        mass: arg(v, "theirTotalMass")?,
        dt: arg(v, "deltaTime")?,
    };
    Ok(Some(V::F32(handle_rigidbody_collision(arg(v, "trackSpeed")?, hit, None)).json()))
}

fn handle_train_collision(w: &mut World, v: &Vector) -> Out {
    let (front, forward, theirs) = (arg::<bool>(v, "front")?, arg::<Vec3>(v, "forwardVector")?, entity_arg(w, v, "theirTrain")?);
    let (speed, dt, state) = (arg(v, "trackSpeed")?, arg(v, "deltaTime")?, arg::<StaticCollision>(v, "wasStaticColliding")?);
    on_this(w, v, |w, e| {
        let at = world_frame(w, train_tick::ends(w, &cars_of(w, e)?)[usize::from(!front)].0).0;
        let set = set_of(w, e).ok_or("no complete train")?;
        let end = CollisionEnd {
            our_car: e.to_bits(),
            forward: arr(forward),
            at_our_front: front,
            at_end_of_line: false,
            our_total_mass: set.mass,
            other_end_state: StaticCollision::Free,
            time_since_last_change: 0.0,
        };
        let mut ours = EndState { state, ..if front { set.front.clone() } else { set.rear.clone() } };
        Ok(V::F32(train_hit::train_collision(w, (e, at), speed, end, theirs, dt, &mut ours)))
    })
}

fn move_other_train_car(w: &mut World, v: &Vector) -> Out {
    let (e, prev) = (entity_arg(w, v, "trainCar")?, entity_arg(w, v, "prevTrainCar")?);
    on_this(w, v, |w, _| {
        train_tick::move_other_train_car(w, e, prev);
        Ok(V::Null)
    })
}

fn other_train_car_tick(w: &mut World, v: &Vector) -> Out {
    let e = crate::vector::host(w, v)?;
    let path = v.args.get("theirTrackSpline").and_then(|s| s.get("spline")).and_then(Value::as_str).ok_or("theirTrackSpline not recorded")?;
    let dist: f32 = arg(v, "prevSplineDist")?;
    // Gotcha: a prefab's splines share one path; it is the front section of the car ahead, which stands at `prevSplineDist`
    let ahead = v.pre.nodes.iter().find_map(|n| {
        let c = net_entity(w, &Value::from(n.id?)).ok()??;
        let t = w.get::<TrackUser>(c).filter(|t| c != e && t.dist.to_bits() == dist.to_bits())?;
        (w.resource::<TrainTracks>().splines[t.spline].path == path).then_some(t.spline)
    });
    let spline = ahead.ok_or("no recorded car stands at theirTrackSpline")?;
    let from = TrackUser { spline, dist };
    train_tick::other_train_car_tick(w, e, from, arg(v, "distanceOffset")?);
    Ok(None)
}

fn movement_tick(w: &mut World, v: &Vector) -> Out {
    let dt = arg(v, "dt")?;
    on_this(w, v, |w, e| {
        let cars = cars_of(w, e)?;
        let set = set_of(w, e).ok_or("no complete train")?;
        let (forces, mass, ends) = (set.forces, set.mass, train_tick::ends(w, &cars));
        train_tick::movement_tick(w, e, &cars, ends, forces, mass, dt);
        Ok(V::Null)
    })
}

fn params_tick(w: &mut World, v: &Vector) -> Out {
    on_this(w, v, |w, e| {
        let cars = cars_of(w, e)?;
        train_tick::params_tick(w, &cars);
        Ok(V::Null)
    })
}

fn update_tick(w: &mut World, v: &Vector) -> Out {
    let dt = arg(v, "dt")?;
    on_this(w, v, |w, e| {
        train_tick::update_tick(w, e, dt);
        Ok(V::Null)
    })
}

fn reduce_speed_by(w: &mut World, v: &Vector) -> Out {
    let change = arg(v, "velChange")?;
    on_this(w, v, |w, e| {
        train_barricade::reduce_speed_by(w, e, change);
        Ok(V::Null)
    })
}

fn get_all(w: &mut World, v: &Vector) -> Out {
    on_this(w, v, |w, e| {
        let all = train_sets::get_all(w, e).to_v(w);
        crate::vector::answers::put_out("result", all);
        Ok(V::Null)
    })
}

fn try_couple(w: &mut World, v: &Vector) -> Out {
    let (them, at) = (entity_arg(w, v, "them")?, arg::<i32>(v, "ourLocation")?);
    on_this(w, v, |w, e| Ok(V::Bool(train_couple::try_couple(w, e, them, at == 0))))
}

fn uncouple(w: &mut World, v: &Vector) -> Out {
    let front = arg(v, "front")?;
    on_this(w, v, |w, e| {
        train_couple::uncouple(w, e, front);
        Ok(V::Null)
    })
}

/// `trainTrigger` is recorded without its end, which only the later push asks for.
pub(super) fn custom_collision(w: &mut World, v: &Vector) -> Out {
    let (e, train) = (crate::vector::host(w, v)?, entity_arg(w, v, "train")?);
    Ok(Some(V::Bool(train_barricade::custom_collision(w, e, train, true)).json()))
}

macro_rules! invokers {
    ($($by_value:literal $tag:literal => $f:ident;)*) => {$(
        crate::probe::inventory::submit! {
            crate::vector::Invoker { tag: $tag, site: concat!(module_path!(), "::", stringify!($f)), params: None, by_value: $by_value, call: $f }
        }
    )*};
}
pub(super) use invokers;

invokers! {
    true "CompleteTrain.ApplyCollisionsToTrackSpeed" => apply_collisions_to_track_speed;
    true "CompleteTrain.GetIsCoupledBackwards" => get_is_coupled_backwards;
    true "CompleteTrain.GetTotalPushingForces" => get_total_pushing_forces;
    true "CompleteTrain.GetTotalPushingMass" => get_total_pushing_mass;
    true "CompleteTrain.GetTrackSelection" => get_track_selection;
    true "CompleteTrain.HandleRigidbodyCollision" => handle_rigid_body;
    true "CompleteTrain.HandleTrainCollision" => handle_train_collision;
    true "CompleteTrain.MoveOtherTrainCar" => move_other_train_car;
    true "CompleteTrain.MovementTick" => movement_tick;
    true "CompleteTrain.ParamsTick" => params_tick;
    true "CompleteTrain.UpdateTick" => update_tick;
    true "CompleteTrain.ReduceSpeedBy" => reduce_speed_by;
    true "TrainCouplingController.GetAll" => get_all;
    true "TrainCouplingController.TryCouple" => try_couple;
    true "TrainCouplingController.Uncouple" => uncouple;
    false "TrainCar.OtherTrainCarTick" => other_train_car_tick;
}
