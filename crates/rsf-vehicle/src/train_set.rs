//! A `CompleteTrain`'s membership: building one from the couplings, the cars' backwards flags,
//! players aboard, `TrainCar`'s flag reaction and decay tick. Each car's fields and the train
//! objects are the engine's ([`TrainSetEnv`]).

use crate::flags::{RESERVED2, RESERVED3};
use crate::train_car::{Coupling, Decay, TrainCarEnv, get_all, get_decay_minutes, get_track_speed, is_coupled_backwards, remove_from_complete_train};

/// One `CompleteTrain` object's own fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrainSet {
    pub disposed: bool,
    pub train_cars: Vec<u64>,
    pub track_speed: f32,
    pub prev_track_speed: f32,
    pub last_moving_time: f32,
    /// `timeSinceLastChange`'s origin.
    pub last_change: f32,
    pub primary: u64,
}

pub trait TrainSetEnv: TrainCarEnv {
    /// A live `CompleteTrain` by handle.
    fn train(&mut self, id: u64) -> &mut TrainSet;
    /// `new CompleteTrain(cars)` without its `Init` (a fresh handle, empty).
    fn alloc_train(&mut self) -> u64;
    /// `CompleteTrain.ParamsTick()`
    fn params_tick(&mut self, train: u64);
    /// A car's `completeTrain`, `coupledBackwards`, `savedTrackSpeed`.
    fn car_train(&mut self, car: u64) -> Option<u64>;
    fn set_car_train(&mut self, car: u64, train: Option<u64>);
    fn car_coupled_backwards(&mut self, car: u64) -> bool;
    fn set_car_coupled_backwards(&mut self, car: u64, b: bool);
    fn car_saved_track_speed(&mut self, car: u64) -> f32;
    fn set_car_saved_track_speed(&mut self, car: u64, v: f32);
    /// `networkUpdateOnCompleteTrainChange` (virtual; false on `TrainCar`).
    fn network_update_on_train_change(&mut self, car: u64) -> bool;
    /// `platformParentTrigger.entityContents` holds a player (`ToPlayer() != null`).
    fn platform_has_player(&mut self, car: u64) -> bool;
    /// `isSpawned`
    fn is_spawned(&mut self, ent: u64) -> bool;
    /// `CanDieFromDecayNow()`, `ActualDeath()`
    fn can_die_from_decay_now(&mut self, car: u64) -> bool;
    fn actual_death(&mut self, car: u64);
    /// `collider.ToBaseEntity()`
    fn collider_entity(&mut self, collider: u64) -> Option<u64>;
    /// `parentEntity.Get(serverside)` when `IsValid()`.
    fn valid_parent(&mut self, ent: u64) -> Option<u64>;
}

/// port: TrainCar.AnyPlayersOnTrainCar()
pub fn any_players_on_train_car(env: &mut dyn TrainSetEnv, car: u64) -> bool {
    env.any_mounted(car) || env.platform_has_player(car)
}

/// port: CompleteTrain.AnyPlayersOnTrain()
pub fn any_players_on_train(env: &mut dyn TrainSetEnv, train: u64) -> bool {
    if env.train(train).disposed {
        return false;
    }
    let cars = env.train(train).train_cars.clone();
    cars.into_iter().any(|c| any_players_on_train_car(env, c))
}

/// `TrainCar.decayingFor`, `lastDecayTick` and the decay fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DecayState {
    pub decaying_for: f32,
    pub last_decay_tick: f32,
    pub decay: Decay,
}

/// port: TrainCar.DecayTick()
pub fn decay_tick(env: &mut dyn TrainSetEnv, car: u64, d: &mut DecayState) {
    let Some(train) = env.car_train(car) else {
        return;
    };
    let flag = env.has_driver(car) || any_players_on_train(env, train);
    if flag {
        d.decaying_for = 0.0;
    }
    let num = get_decay_minutes(env, car, &d.decay, flag) * 60.0;
    let time = env.time();
    let num2 = time - d.last_decay_tick;
    d.last_decay_tick = time;
    if num != f32::INFINITY {
        d.decaying_for += num2;
        if d.decaying_for >= num && env.can_die_from_decay_now(car) {
            env.actual_death(car);
        }
    }
}

/// port: CompleteTrain.GetIsCoupledBackwards(Int32)
pub fn is_coupled_backwards_at(env: &mut dyn TrainSetEnv, train: u64, index: i32) -> bool {
    let t = env.train(train);
    if t.disposed || t.train_cars.len() == 1 || index < 0 || index as usize > t.train_cars.len() - 1 {
        return false;
    }
    let (car, prev) = (t.train_cars[index as usize], (index > 0).then(|| t.train_cars[index as usize - 1]));
    let Some(prev) = prev else {
        return env.flags_of(car) & RESERVED2 == RESERVED2;
    };
    match env.coupled_to(Coupling { owner: car, front: true }) {
        Some(c) => c.owner != prev,
        None => true,
    }
}

/// port: CompleteTrain.GetIsCoupledBackwards(TrainCar)
pub fn is_coupled_backwards_for(env: &mut dyn TrainSetEnv, train: u64, car: u64) -> bool {
    if env.train(train).disposed {
        return false;
    }
    let i = env.train(train).train_cars.iter().position(|&c| c == car).map_or(-1, |i| i as i32);
    is_coupled_backwards_at(env, train, i)
}

/// port: TrainCar.SetNewCompleteTrain(CompleteTrain)
pub fn set_new_complete_train(env: &mut dyn TrainSetEnv, car: u64, ct: u64) {
    if env.car_train(car) == Some(ct) {
        return;
    }
    let mut cur = env.car_train(car);
    remove_from_complete_train(env, car, &mut cur);
    env.set_car_train(car, Some(ct));
    let b = is_coupled_backwards_for(env, ct, car);
    env.set_car_coupled_backwards(car, b);
    if env.network_update_on_train_change(car) {
        env.send_network_update(car);
    }
}

fn car_track_speed(env: &mut dyn TrainSetEnv, car: u64) -> f32 {
    let back = env.car_coupled_backwards(car);
    match env.car_train(car) {
        None => get_track_speed(car, None, back),
        Some(t) => {
            let s = env.train(t).clone();
            get_track_speed(car, Some((s.disposed, &s.train_cars, s.track_speed)), back)
        }
    }
}

/// port: CompleteTrain.Init(List`1) — the cars' mean saved track speed (signed by direction).
pub fn init(env: &mut dyn TrainSetEnv, train: u64, all_train_cars: Vec<u64>) {
    let now = env.time();
    {
        let t = env.train(train);
        t.train_cars = all_train_cars.clone();
        t.last_change = now;
        t.last_moving_time = now;
        t.primary = all_train_cars[0];
    }
    for &c in &all_train_cars {
        if env.car_train(c).is_some() {
            let s = car_track_speed(env, c);
            env.set_car_saved_track_speed(c, s);
        }
    }
    let mut num = 0.0f32;
    for &c in &all_train_cars {
        if env.car_train(c) != Some(train) {
            set_new_complete_train(env, c, train);
            let back = is_coupled_backwards(env.car_train(c).is_some(), env.car_coupled_backwards(c));
            let saved = env.car_saved_track_speed(c);
            num = if back { num - saved } else { num + saved };
        }
    }
    let t = env.train(train);
    t.track_speed = (num as f64 / all_train_cars.len() as f32 as f64) as f32;
    t.prev_track_speed = t.track_speed;
    env.params_tick(train);
}

/// port: TrainCar.UpdateCompleteTrain()
pub fn update_complete_train(env: &mut dyn TrainSetEnv, car: u64) {
    let mut result = Vec::new();
    get_all(env, car, &mut result);
    let ct = env.alloc_train();
    init(env, ct, result);
    set_new_complete_train(env, car, ct);
}

/// port: TrainCar.ServerFlagsChanged(Flags,Flags) — a coupling flag (`Reserved2`/`Reserved3`) flip
/// rebuilds the train.
pub fn server_flags_changed(env: &mut dyn TrainSetEnv, car: u64, old: i32, next: i32) {
    let flip = |f: i32| (next & f == f) != (old & f == f);
    if env.is_spawned(car) && (flip(RESERVED2) || flip(RESERVED3)) {
        update_complete_train(env, car);
    }
}

/// port: TrainCar.OnFlagsChanged(Flags,Flags) — past `base.OnFlagsChanged`.
pub fn on_flags_changed(env: &mut dyn TrainSetEnv, car: u64, old: i32, next: i32) {
    if old != next {
        server_flags_changed(env, car, old, next);
    }
}

/// port: TrainCar.ColliderIsPartOfTrain(Collider)
pub fn collider_is_part_of_train(env: &mut dyn TrainSetEnv, car: u64, collider: u64) -> bool {
    let Some(e) = env.collider_entity(collider) else {
        return false;
    };
    if e == car {
        return true;
    }
    env.valid_parent(e) == Some(car)
}
