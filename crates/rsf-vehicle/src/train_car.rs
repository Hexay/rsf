//! `TrainCar`'s wheels, client update, station and train membership; `TrainTrackSpline`'s user
//! list; `TrainCouplingController.GetAll`; `TrainEngine.ServerInit`. Splines, couplings and the
//! `CompleteTrain` object are the engine's ([`TrainCarEnv`]).

use crate::entity::EntityEnv;
use crate::math::{Quat, V3, add, rotate};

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
    /// `transform.rotation`
    fn rotation(&mut self, ent: u64) -> Quat;
    /// `BaseVehicle.IsMoving()`
    fn train_is_moving(&mut self, ent: u64) -> bool;
    /// `GetNetworkTime()`
    fn network_time(&mut self, ent: u64) -> f32;
    /// `ClientRPC(NetworkGroup("BaseTrainUpdate"), time, frontBogieYRot, rearBogieYRot)`
    fn client_rpc_train_update(&mut self, ent: u64, time: f32, front_yaw: f32, rear_yaw: f32);
    /// `FrontTrackSection.isStation` (`None`: no front section).
    fn front_section_is_station(&mut self, ent: u64) -> Option<bool>;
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
    add(p, rotate(q, front_bogie_local_offset))
}

/// port: TrainCar.GetRearWheelPos()
pub fn rear_wheel_pos(env: &mut dyn TrainCarEnv, ent: u64, rear_bogie_local_offset: V3) -> V3 {
    let (p, q) = (env.position(ent), env.rotation(ent));
    add(p, rotate(q, rear_bogie_local_offset))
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
    env.inverse_transform_point(ent, add(p, rotate(q, center)))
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
