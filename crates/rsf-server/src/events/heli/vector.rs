//! The vector harness's view of a patrol heli (crate::vector, docs/net/PROBES.md § Vectors,
//! component nodes): vanilla's components live on ours' `PatrolHeli`, so a component node at
//! `myAI` (PatrolHelicopterAI), `myAI.leftGun`/`rightGun` (HelicopterTurret) or
//! `~AIHelicopterAnimation` (the host GameObject's) maps onto its fields; `&mut PatrolHeli`/`&mut Gun` params decode from
//! the host and are put back as `with_heli` does.

use bevy_ecs::prelude::World;
use serde_json::Value;

use super::guns::Gun;
use super::targets::TargetInfo;
use super::{PatrolHeli, State, data::HeliData, flight};
use crate::probe::V;
use crate::vector::{Cx, FromProbe, Json, Leaf, ToWorld, Vector};

impl crate::probe::ProbeHost for PatrolHeli {}

impl crate::probe::ProbeHost for Gun {}

impl crate::probe::ProbeHost for super::anim::Anim {}

impl FromProbe for PatrolHeli {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        cx.world.get::<PatrolHeli>(cx.host()?).cloned().ok_or_else(|| "this: no PatrolHeli".into())
    }
}

impl ToWorld for PatrolHeli {
    fn put(self, world: &mut World, v: &Vector) -> Result<(), String> {
        let e = crate::vector::host(world, v)?;
        flight::write_pose(world, e, &self);
        world.entity_mut(e).insert(self);
        Ok(())
    }
}

/// `leftGun` = `guns[0]`.
fn gun_index(v: &Vector) -> Result<usize, String> {
    match v.this().and_then(|n| n.at.as_deref()) {
        Some("myAI.leftGun") => Ok(0),
        Some("myAI.rightGun") => Ok(1),
        at => Err(format!("this: not a door gun ({at:?})")),
    }
}

impl FromProbe for Gun {
    fn from_probe(cx: &mut Cx, _: &str) -> Result<Self, String> {
        let h = cx.world.get::<PatrolHeli>(cx.host()?).ok_or("this: no PatrolHeli")?;
        Ok(h.guns[gun_index(cx.v)?])
    }
}

impl ToWorld for Gun {
    fn put(self, world: &mut World, v: &Vector) -> Result<(), String> {
        let (e, i) = (crate::vector::host(world, v)?, gun_index(v)?);
        world.get_mut::<PatrolHeli>(e).ok_or("this: no PatrolHeli")?.guns[i] = self;
        Ok(())
    }
}

impl Leaf for State {
    fn to_v(&self, _: &World) -> V {
        V::Int(*self as i64)
    }
    fn from_json(v: &Value, _: &World) -> Result<Self, String> {
        let all = [State::Idle, State::Move, State::Orbit, State::Strafe, State::Patrol, State::OrbitStrafe, State::Flee, State::Death];
        all.into_iter().find(|s| v.as_i64() == Some(*s as i64)).ok_or_else(|| format!("aiState {v}"))
    }
}

/// `AIHelicopterAnimation.UpdateAnimation`'s invoker: the component's params from the heli data,
/// `Time.time` and `Time.deltaTime` from the bench clock.
pub fn update_animation(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let time = crate::determinism::start::time(world);
    on_anim(world, v, |p, h, dt| super::anim::update(p, h, time, dt))
}

/// `f` on the host's heli with the component's params and `Time.deltaTime`, as [`update_animation`].
fn on_anim(world: &mut World, v: &Vector, f: impl FnOnce(&super::anim::AnimParams, &mut PatrolHeli, f32)) -> Result<Option<Json>, String> {
    let e = crate::vector::host(world, v)?;
    let p = world.resource::<HeliData>().params.anim;
    let dt = world.resource::<crate::sim::SimTime>().delta;
    super::with_heli(world, e, |_, h| f(&p, h, dt)).ok_or("this: no PatrolHeli")?;
    Ok(None)
}

/// `AIHelicopterAnimation.UpdateForwardBackTilting`'s invoker.
pub fn update_forward_back_tilting(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    on_anim(world, v, super::anim::update_forward_back_tilting)
}

/// `AIHelicopterAnimation.UpdateStrafeTilting`'s invoker.
pub fn update_strafe_tilting(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    on_anim(world, v, super::anim::update_strafe_tilting)
}

/// `AIHelicopterAnimation.ModifyHelicopterAngles`'s invoker.
pub fn modify_helicopter_angles(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    on_anim(world, v, |p, h, _| super::anim::modify_helicopter_angles(p, &mut h.anim))
}

// one GameObject: the host's transform is every part's
crate::part_fields!(PatrolHeli {
    "transform.rotation" => |h| h.rot;
    "myAI.transform.rotation" => |h| h.rot;
    "~AIHelicopterAnimation.transform.rotation" => |h| h.rot;
    "myAI._currentState" => |h| h.state;
    "myAI.destination" => |h| h.destination;
    "myAI.interestZoneOrigin" => |h| h.interest_zone_origin;
    "myAI.hasInterestZone" => |h| h.has_interest_zone;
    "myAI.moveSpeed" => |h| h.move_speed;
    "myAI.targetRotation" => |h| h.target_rotation;
    "myAI.targetWindVec" => |h| h.target_wind_vec;
    "myAI.targetThrottleSpeed" => |h| h.target_throttle_speed;
    "myAI.throttleSpeed" => |h| h.throttle_speed;
    "myAI.maxRotationSpeed" => |h| h.max_rotation_speed;
    "myAI.rotationSpeed" => |h| h.rotation_speed;
    "myAI._aimTarget" => |h| h.aim_target;
    "myAI.movementLockingAiming" => |h| h.movement_locking_aiming;
    "myAI.hasAimTarget" => |h| h.has_aim_target;
    "myAI.aimDoorSide" => |h| h.aim_door_side;
    "myAI.pushVec" => |h| h.push_vec;
    "myAI._lastPos" => |h| h.last_pos;
    "myAI._lastMoveDir" => |h| h.last_move_dir;
    "myAI.isDead" => |h| h.is_dead;
    "myAI.isRetiring" => |h| h.is_retiring;
    "myAI.spawnTime" => |h| h.spawn_time;
    "myAI.lastDamageTime" => |h| h.last_damage_time;
    "myAI.forceTerrainPushback" => |h| h.force_terrain_pushback;
    "myAI.destination_min_dist" => |h| h.destination_min_dist;
    "myAI._lastThinkTime" => |h| h.last_think_time;
    "myAI.restrictedPatrolSize" => |h| h.restricted_patrol_size;
    "myAI.deathTimeout" => |h| h.death_timeout;
    "myAI.didImpact" => |h| h.did_impact;
    "myAI.reachedSpinoutLocation" => |h| h.reached_spinout_location;
    "myAI.currentOrbitDistance" => |h| h.current_orbit_distance;
    "myAI.currentOrbitTime" => |h| h.current_orbit_time;
    "myAI.hasEnteredOrbit" => |h| h.has_entered_orbit;
    "myAI.orbitStartTime" => |h| h.orbit_start_time;
    "myAI.maxOrbitDuration" => |h| h.max_orbit_duration;
    "myAI.breakingOrbit" => |h| h.breaking_orbit;
    "myAI.orbitPointsReached" => |h| h.orbit_points_reached;
    "myAI.didGetToDesination" => |h| h.did_get_to_destination;
    "myAI.arrivalTime" => |h| h.arrival_time;
    "myAI.leftTubeFiredLast" => |h| h.left_tube_fired_last;
    "myAI.lastRocketTime" => |h| h.last_rocket_time;
    "myAI.numRocketsLeft" => |h| h.num_rockets_left;
    "myAI.strafe_target_position" => |h| h.strafe_target_position;
    "myAI.puttingDistance" => |h| h.putting_distance;
    "myAI.passNapalm" => |h| h.pass_napalm;
    "myAI.useNapalm" => |h| h.use_napalm;
    "myAI.lastNapalmTime" => |h| h.last_napalm_time;
    "myAI.lastStrafeTime" => |h| h.last_strafe_time;
    "myAI.strafe_target" => |h| h.strafe_target;
    "myAI.cached_strafe_pos" => |h| h.cached_strafe_pos;
    "myAI.get_out_of_strafe_distance" => |h| h.get_out_of_strafe_distance;
    "lastNetworkUpdate" => |h| h.last_network_update;
    "spotlightTarget" => |h| h.spotlight_target;
    "myAI.leftGun._target" => |h| h.guns[0].target;
    "myAI.leftGun.lastBurstTime" => |h| h.guns[0].last_burst;
    "myAI.leftGun.lastFireTime" => |h| h.guns[0].last_fire;
    "myAI.leftGun.lastSeenTargetTime" => |h| h.guns[0].last_seen;
    "myAI.leftGun.targetVisible" => |h| h.guns[0].visible;
    "myAI.rightGun._target" => |h| h.guns[1].target;
    "myAI.rightGun.lastBurstTime" => |h| h.guns[1].last_burst;
    "myAI.rightGun.lastFireTime" => |h| h.guns[1].last_fire;
    "myAI.rightGun.lastSeenTargetTime" => |h| h.guns[1].last_seen;
    "myAI.rightGun.targetVisible" => |h| h.guns[1].visible;
    "~AIHelicopterAnimation.lastPosition" => |h| h.anim.last_position;
    "~AIHelicopterAnimation.lastForwardBackScalar" => |h| h.anim.forward_back;
    "~AIHelicopterAnimation.lastStrafeScalar" => |h| h.anim.strafe;
    "~AIHelicopterAnimation.smoothedTime" => |h| h.anim.smoothed_time;
    "rotorPivot.transform.localRotation" => |h| h.anim.rotor_pivot;
});

crate::probe::inventory::submit! {
    crate::watch::Field { path: "myAI.helicopterBase", read: |w, e| w.get::<PatrolHeli>(e).map(|_| V::ent(w, e)), set: None }
}

/// `_targetSet` (the players `_targetList` holds): targets `_targetList`'s leaves built keep their
/// list order; a player new to it gets a zeroed `TargetInfo`, so a vector recording the set alone
/// builds exactly only for a fn reading the set alone (IsAlreadyInTargets).
fn set_target_set(world: &mut World, e: bevy_ecs::entity::Entity, v: &Value) -> Result<(), String> {
    let ids = v.as_array().ok_or_else(|| format!("_targetSet: not a list: {v}"))?;
    let plys = ids.iter().map(|id| crate::vector::net_entity(world, id)?.ok_or_else(|| "_targetSet: null".to_owned())).collect::<Result<Vec<_>, _>>()?;
    let h = world.get_mut::<PatrolHeli>(e).ok_or("this: no PatrolHeli")?.into_inner();
    let mut targets: Vec<TargetInfo> = std::mem::take(&mut h.targets).into_iter().filter(|t| plys.contains(&t.ply)).collect();
    for ply in plys {
        if !targets.iter().any(|t| t.ply == ply) {
            targets.push(TargetInfo { ply, last_seen: 0.0, visible_for: 0.0, next_los: 0.0 });
        }
    }
    h.targets = targets;
    Ok(())
}

/// One `_targetList.*.<leaf>` key: that member of each target, in list order. A shorter list
/// drops targets, a longer one adds blanks whose `ply` key fills them in (it sorts after
/// `lastSeenTime`/`nextLOSCheck`, before `visibleFor` and `_targetSet`: every order works).
fn set_target_leaf<T: Leaf>(world: &mut World, e: bevy_ecs::entity::Entity, v: &Value, put: fn(&mut TargetInfo, T) -> Result<(), String>) -> Result<(), String> {
    let items = v.as_array().ok_or_else(|| format!("_targetList: not a list: {v}"))?;
    let xs = items.iter().map(|x| T::from_json(x, world)).collect::<Result<Vec<_>, _>>()?;
    let h = world.get_mut::<PatrolHeli>(e).ok_or("this: no PatrolHeli")?.into_inner();
    let blank = TargetInfo { ply: bevy_ecs::entity::Entity::PLACEHOLDER, last_seen: f32::INFINITY, visible_for: 0.0, next_los: 0.0 };
    h.targets.resize(xs.len(), blank);
    h.targets.iter_mut().zip(xs).try_for_each(|(t, x)| put(t, x))
}

fn read_target_leaf(w: &World, e: bevy_ecs::entity::Entity, get: fn(&TargetInfo, &World) -> V) -> Option<V> {
    w.get::<PatrolHeli>(e).map(|h| V::Json(Value::Array(h.targets.iter().map(|t| get(t, w).json()).collect())))
}

macro_rules! target_leaves {
    ($($path:literal: $t:ty => |$ti:ident, $x:ident| $put:expr, |$ri:ident, $w:ident| $get:expr;)*) => {$(
        crate::probe::inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| read_target_leaf(w, e, |$ri, $w| $get),
                set: Some(|w, e, v| set_target_leaf::<$t>(w, e, v, |$ti, $x| $put)),
            }
        }
    )*};
}

target_leaves! {
    "myAI._targetList.*.ply": Option<bevy_ecs::entity::Entity> => |t, x| {
        t.ply = x.ok_or("_targetList: null ply")?;
        Ok(())
    }, |t, w| V::ent(w, t.ply);
    "myAI._targetList.*.lastSeenTime": f32 => |t, x| {
        t.last_seen = x;
        Ok(())
    }, |t, _w| V::F32(t.last_seen);
    "myAI._targetList.*.visibleFor": f32 => |t, x| {
        t.visible_for = x;
        Ok(())
    }, |t, _w| V::F32(t.visible_for);
    "myAI._targetList.*.nextLOSCheck": f32 => |t, x| {
        t.next_los = x;
        Ok(())
    }, |t, _w| V::F32(t.next_los);
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "myAI._targetSet",
        read: |w, e| w.get::<PatrolHeli>(e).map(|h| V::Json(Value::Array(h.targets.iter().map(|t| V::ent(w, t.ply).json()).collect()))),
        set: Some(set_target_set),
    }
}
crate::part_consts!(PatrolHeli {
    "myAI.shouldDebug" => |w| false;
    "myAI.leftGun.left" => |w| true;
    "myAI.rightGun.left" => |w| false;
    "myAI.leftGun.fireRate" => |w| w.resource::<HeliData>().params.guns[0].fire_rate;
    "myAI.leftGun.burstLength" => |w| w.resource::<HeliData>().params.guns[0].burst_length;
    "myAI.leftGun.timeBetweenBursts" => |w| w.resource::<HeliData>().params.guns[0].time_between_bursts;
    "myAI.leftGun.maxTargetRange" => |w| w.resource::<HeliData>().params.guns[0].max_target_range;
    "myAI.leftGun.loseTargetAfter" => |w| w.resource::<HeliData>().params.guns[0].lose_target_after;
    "myAI.rightGun.fireRate" => |w| w.resource::<HeliData>().params.guns[1].fire_rate;
    "myAI.rightGun.burstLength" => |w| w.resource::<HeliData>().params.guns[1].burst_length;
    "myAI.rightGun.timeBetweenBursts" => |w| w.resource::<HeliData>().params.guns[1].time_between_bursts;
    "myAI.rightGun.maxTargetRange" => |w| w.resource::<HeliData>().params.guns[1].max_target_range;
    "myAI.rightGun.loseTargetAfter" => |w| w.resource::<HeliData>().params.guns[1].lose_target_after;
    "bulletDamage" => |w| w.resource::<HeliData>().params.bullet_damage;
    "myAI.maxSpeed" => |w| w.resource::<HeliData>().params.max_speed;
    "myAI.courseAdjustLerpTime" => |w| w.resource::<HeliData>().params.course_adjust_lerp_time;
    "myAI.windForce" => |w| w.resource::<HeliData>().params.wind_force;
    "myAI.terrainPushForce" => |w| w.resource::<HeliData>().params.terrain_push_force;
    "myAI.obstaclePushForce" => |w| w.resource::<HeliData>().params.obstacle_push_force;
    "myAI.windVec" => |w| w.resource::<HeliData>().params.wind_vec;
    "myAI.oceanDepthTargetCutoff" => |w| w.resource::<HeliData>().params.ocean_depth_target_cutoff;
    "~AIHelicopterAnimation.degreeMax" => |w| w.resource::<HeliData>().params.anim.degree_max;
    "~AIHelicopterAnimation.impactSwayAmount" => |w| w.resource::<HeliData>().params.anim.impact_sway_amount;
    "~AIHelicopterAnimation.swayAmount" => |w| w.resource::<HeliData>().params.anim.sway_amount;
    "~AIHelicopterAnimation.swaySmoothingFactor" => |w| w.resource::<HeliData>().params.anim.sway_smoothing_factor;
});
