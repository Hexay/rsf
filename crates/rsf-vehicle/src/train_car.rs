//! `TrainCar`'s wheels, client update, station and train membership; `TrainTrackSpline`'s user
//! list; `TrainCouplingController.GetAll`; `TrainEngine.ServerInit`. Splines, couplings and the
//! `CompleteTrain` object are the engine's ([`TrainCarEnv`]).

use crate::entity::EntityEnv;
use crate::math::{Quat, V3, add};

/// One end of a car: `TrainCoupling` (`front`: `isFrontCoupling`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Coupling {
    pub owner: u64,
    pub front: bool,
}

impl Coupling {
    /// `GetOppositeCoupling()`: the other end of the same car.
    pub fn opposite(self) -> Self {
        Coupling { owner: self.owner, front: !self.front }
    }
}

pub trait TrainCarEnv: EntityEnv {
    /// `BaseVehicle.IsMoving()`
    fn train_is_moving(&mut self, ent: u64) -> bool;
    /// `GetNetworkTime()`
    fn network_time(&mut self, ent: u64) -> f32;
    /// `ClientRPC(NetworkGroup("BaseTrainUpdate"), time, frontBogieYRot, rearBogieYRot)`
    fn client_rpc_train_update(&mut self, ent: u64, time: f32, front_yaw: f32, rear_yaw: f32);
    /// `FrontTrackSection.isStation` (`None`: no front section).
    fn front_section_is_station(&mut self, ent: u64) -> Option<bool>;
    /// `FrontTrackSection.aboveGroundSpawn` (`None`: no front section).
    fn front_section_above_ground_spawn(&mut self, ent: u64) -> Option<bool>;
    /// A spline's `trackUsers`.
    fn track_users(&mut self, spline: u64) -> &mut std::collections::BTreeSet<u64>;
    /// `completeTrain.ContainsOnly(car)`, `Dispose()`, `RemoveTrainCar(car)`.
    fn complete_train_contains_only(&mut self, train: u64, car: u64) -> bool;
    fn complete_train_dispose(&mut self, train: u64);
    fn complete_train_remove_car(&mut self, train: u64, car: u64);
    /// `coupling.CoupledTo`
    fn coupled_to(&mut self, c: Coupling) -> Option<Coupling>;
    /// `coupling.IsCoupled` (its owner's coupling flag).
    fn is_coupled(&mut self, c: Coupling) -> bool;
    /// `new EngineDamageOverTime(engineDamageToSlow, engineDamageTimeframe, OnEngineTookHeavyDamage)`
    fn create_engine_damage(&mut self, ent: u64);
    /// `engineWorldCol.transform` `(position, rotation)` and its `center`.
    fn engine_world_col(&mut self, ent: u64) -> (V3, Quat, V3);
    /// `transform.InverseTransformPoint(p)`
    fn inverse_transform_point(&mut self, ent: u64, p: V3) -> V3;
    /// The base class's `ServerInit()`.
    fn train_base_server_init(&mut self, ent: u64);
}

/// port: TrainCar.IsCoupledBackwards() — `complete_train`: `completeTrain != null`.
pub fn is_coupled_backwards(complete_train: bool, coupled_backwards: bool) -> bool {
    complete_train && coupled_backwards
}

/// port: TrainCar.GetFrontWheelPos()
pub fn front_wheel_pos(env: &mut dyn TrainCarEnv, ent: u64, front_bogie_local_offset: V3) -> V3 {
    let (p, q) = (env.position(ent), env.rotation(ent));
    add(p, crate::math::rotate(q, front_bogie_local_offset))
}

/// port: TrainCar.GetRearWheelPos()
pub fn rear_wheel_pos(env: &mut dyn TrainCarEnv, ent: u64, rear_bogie_local_offset: V3) -> V3 {
    let (p, q) = (env.position(ent), env.rotation(ent));
    add(p, crate::math::rotate(q, rear_bogie_local_offset))
}

/// port: TrainCar.UpdateClients()
pub fn update_clients(env: &mut dyn TrainCarEnv, ent: u64, front_bogie_yaw: f32, rear_bogie_yaw: f32) {
    if env.train_is_moving(ent) {
        let t = env.network_time(ent);
        env.client_rpc_train_update(ent, t, front_bogie_yaw, rear_bogie_yaw);
    }
}

/// port: TrainCar.AnyPlayersNearby(Single)
pub fn any_players_nearby(env: &mut dyn TrainCarEnv, ent: u64, max_dist: f32) -> bool {
    let p = env.position(ent);
    env.has_close_connections(p, max_dist)
}

/// port: TrainCar.get_IsAtAStation()
pub fn is_at_a_station(env: &mut dyn TrainCarEnv, ent: u64) -> bool {
    env.front_section_is_station(ent).unwrap_or(false)
}

/// port: TrainCar.get_IsOnAboveGroundSpawnRail()
pub fn is_on_above_ground_spawn_rail(env: &mut dyn TrainCarEnv, ent: u64) -> bool {
    env.front_section_above_ground_spawn(ent).unwrap_or(false)
}

/// port: TrainCar.set_FrontTrackSection(TrainTrackSpline) — `front`: `_frontTrackSection`.
pub fn set_front_track_section(env: &mut dyn TrainCarEnv, car: u64, front: &mut Option<u64>, value: Option<u64>) {
    if *front == value {
        return;
    }
    if let Some(old) = *front {
        deregister_track_user(env.track_users(old), Some(car));
    }
    *front = value;
    if let Some(new) = value {
        register_track_user(env.track_users(new), car);
    }
}

/// `TrainCar`'s decay fields: `spawnOrigin`, `decayTimeMultiplier`; `decayminutes` the convar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decay {
    pub spawn_origin: V3,
    pub decay_time_multiplier: f32,
    pub decayminutes: f32,
}

impl Default for Decay {
    fn default() -> Self {
        Self { spawn_origin: [0.0; 3], decay_time_multiplier: 1.0, decayminutes: 30.0 }
    }
}

/// port: TrainCar.GetDecayMinutes(Boolean) — infinite near players, at its station or on an
/// above-ground spawn rail.
pub fn get_decay_minutes(env: &mut dyn TrainCarEnv, ent: u64, d: &Decay, has_passengers: bool) -> f32 {
    let flag = is_at_a_station(env, ent) && {
        let p = env.position(ent);
        rsf_unity::arr::distance(d.spawn_origin, p) < 50.0
    };
    if has_passengers || any_players_nearby(env, ent, 30.0) || flag || is_on_above_ground_spawn_rail(env, ent) {
        return f32::INFINITY;
    }
    d.decayminutes * d.decay_time_multiplier
}

/// port: CompleteTrain.GetTrackSpeedFor(TrainCar) — `cars`: `trainCars`; the not-found error log
/// is not ported.
pub fn track_speed_for(disposed: bool, cars: &[u64], car: u64, car_coupled_backwards: bool, track_speed: f32) -> f32 {
    if disposed || !cars.contains(&car) {
        return 0.0;
    }
    if car_coupled_backwards { -track_speed } else { track_speed }
}

/// port: TrainCar.GetTrackSpeed() — `train`: `completeTrain`'s `(disposed, trainCars, trackSpeed)`.
pub fn get_track_speed(car: u64, train: Option<(bool, &[u64], f32)>, coupled_backwards: bool) -> f32 {
    match train {
        None => 0.0,
        Some((disposed, cars, speed)) => track_speed_for(disposed, cars, car, is_coupled_backwards(true, coupled_backwards), speed),
    }
}

/// port: TrainCar.RemoveFromCompleteTrain() — `complete_train`: the car's `completeTrain`.
pub fn remove_from_complete_train(env: &mut dyn TrainCarEnv, car: u64, complete_train: &mut Option<u64>) {
    let Some(t) = *complete_train else {
        return;
    };
    if env.complete_train_contains_only(t, car) {
        env.complete_train_dispose(t);
        *complete_train = None;
    } else {
        env.complete_train_remove_car(t, car);
    }
}

/// port: TrainTrackSpline.get_HasNextTrack()
pub fn has_next_track(next_tracks: usize) -> bool {
    next_tracks > 0
}

/// port: TrainTrackSpline.get_HasPrevTrack()
pub fn has_prev_track(prev_tracks: usize) -> bool {
    prev_tracks > 0
}

/// port: TrainTrackSpline.RegisterTrackUser(ITrainTrackUser) — `trackUsers` is a `HashSet`.
pub fn register_track_user(track_users: &mut std::collections::BTreeSet<u64>, user: u64) {
    // TODO(exact): HashSet<ITrainTrackUser> iterates by slot/hash, not by net id as this set does.
    track_users.insert(user);
}

/// port: TrainTrackSpline.DeregisterTrackUser(ITrainTrackUser)
pub fn deregister_track_user(track_users: &mut std::collections::BTreeSet<u64>, user: Option<u64>) {
    if let Some(u) = user {
        track_users.remove(&u);
    }
}

/// port: TrainCouplingController.GetAll — appends the owner, rear-coupled cars before it
/// (nearest last), front-coupled after.
pub fn get_all(env: &mut dyn TrainCarEnv, owner: u64, result: &mut Vec<u64>) {
    result.push(owner);
    let mut c = env.coupled_to(Coupling { owner, front: false });
    while let Some(x) = c {
        if !env.is_coupled(x) || result.contains(&x.owner) {
            break;
        }
        result.insert(0, x.owner);
        c = env.coupled_to(x.opposite());
    }
    let mut c = env.coupled_to(Coupling { owner, front: true });
    while let Some(x) = c {
        if !env.is_coupled(x) || result.contains(&x.owner) {
            break;
        }
        result.push(x.owner);
        c = env.coupled_to(x.opposite());
    }
}

/// port: TrainEngine.ServerInit() — past `base.ServerInit`: `engineLocalOffset`.
pub fn engine_server_init(env: &mut dyn TrainCarEnv, ent: u64) -> V3 {
    env.train_base_server_init(ent);
    env.create_engine_damage(ent);
    let (p, q, center) = env.engine_world_col(ent);
    let world = add(p, crate::math::rotate(q, center));
    env.inverse_transform_point(ent, world)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_user_set() {
        let mut s = std::collections::BTreeSet::new();
        register_track_user(&mut s, 3);
        register_track_user(&mut s, 3);
        deregister_track_user(&mut s, None);
        assert_eq!(s.len(), 1);
        deregister_track_user(&mut s, Some(3));
        assert!(s.is_empty());
    }
}
