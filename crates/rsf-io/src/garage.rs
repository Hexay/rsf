//! ModularCarGarage's server side past its power (`device::cable`): the occupant car, the lift and
//! its flags. The car, triggers, animation and physics are the host's ([`GarageEnv`]); the
//! garage's own fields are [`Garage`], held by the host next to the node.

use crate::graph::{Io, ON, OPEN, RESERVED6, RESERVED9, RESERVED10, Send};
use crate::trace::{int, traced};

/// `FinishDestroyingChassis` (the chassis-destroy invoke).
pub const FINISH_DESTROYING_CHASSIS: &str = "FinishDestroyingChassis";
const TIME_TO_DESTROY_CHASSIS: f32 = 10.0;
/// `MoveLiftUp` / `MoveLiftDown` invokes (animation: [`move_lift_up`], [`move_lift_down`]).
pub const MOVE_LIFT_UP: &str = "ModularCarGarage.MoveLiftUp";
pub const MOVE_LIFT_DOWN: &str = "ModularCarGarage.MoveLiftDown";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OccupantLock {
    #[default]
    CannotHaveLock = 0,
    NoLock = 1,
    HasLock = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiftState {
    #[default]
    Down,
    Up,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Garage {
    /// port: ModularCarGarage.get_PlatformIsOccupied
    pub platform_is_occupied: bool,
    /// port: ModularCarGarage.get_HasEditableOccupant
    pub has_editable_occupant: bool,
    /// port: ModularCarGarage.get_HasDriveableOccupant
    pub has_driveable_occupant: bool,
    /// port: ModularCarGarage.get_OccupantLockState
    pub occupant_lock_state: OccupantLock,
    pub vehicle_lift_state: LiftState,
    /// `lockedOccupant` (net id).
    pub locked_occupant: Option<u64>,
    /// `magnetSnap != null` (made at ServerInit).
    pub magnet_snap: bool,
    /// `playerTrigger != null`.
    pub has_player_trigger: bool,
    /// SetOccupantState stopped at a RefreshLoot of the host's ([`GarageEnv::refresh_loot`]).
    pub loot_pending: bool,
}

/// SetOccupantState's arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Occupant {
    pub occupied: bool,
    pub editable: bool,
    pub driveable: bool,
    pub lock: OccupantLock,
}

impl Occupant {
    pub const NONE: Self = Self { occupied: false, editable: false, driveable: false, lock: OccupantLock::CannotHaveLock };
}

/// The `vehicleLiftAnim[animName]` state MoveLiftDown reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiftAnim {
    pub length: f32,
    pub is_playing: bool,
    /// `vehicleLift.transform.position`, `downPos`.
    pub lift_pos: [f32; 3],
    pub down_pos: [f32; 3],
}

/// The engine and the occupant car (a ModularCar, the vehicle line's).
pub trait GarageEnv {
    /// `occupantTrigger.carOccupant`.
    fn trigger_car(&mut self, id: u64) -> Option<u64>;
    fn car_is_fully_spawned(&mut self, car: u64) -> bool;
    /// `carOccupant.inEditableLocation`, `immuneToDecay` =.
    fn car_set_mode(&mut self, car: u64, in_editable_location: bool, immune_to_decay: bool);
    /// `Vector3.SqrMagnitude(car.position - vehicleLiftPos.position)`.
    fn car_lift_sqr_distance(&mut self, id: u64, car: u64) -> f32;
    fn car_could_be_edited(&mut self, car: u64) -> bool;
    fn car_is_complete(&mut self, car: u64) -> bool;
    fn car_speed(&mut self, car: u64) -> f32;
    fn car_is_kinematic(&mut self, car: u64) -> bool;
    fn car_has_any_modules(&mut self, car: u64) -> bool;
    /// `CarLock.CanHaveALock()`, `CarLock.HasALock`.
    fn car_lock(&mut self, car: u64) -> (bool, bool);
    fn car_remove_lock(&mut self, car: u64);
    /// `DisablePhysics()` / `EnablePhysics()`.
    fn car_physics(&mut self, car: u64, enabled: bool);
    /// `magnetSnap.FixedUpdate(car.transform)`.
    fn magnet_snap(&mut self, id: u64, car: u64);
    /// `playerTrigger.HasAnyContents`.
    fn player_trigger_has_any_contents(&mut self, id: u64) -> bool;
    /// `RefreshLoot`: each looting player's `loot.Clear()` then `PlayerOpenLoot`. `true`: the host does it once the
    /// graph is back in the world, then calls [`refresh_lift_state`] and [`hold_occupant`].
    fn refresh_loot(&mut self, id: u64) -> bool;
    /// `Vis.Colliders(position, radius, layerMask)`: each sleeping attached rigidbody woken.
    fn wake_rigidbodies(&mut self, id: u64, radius: f32, mask: i32);
    /// `vehicleLiftAnim`: `None` when the garage has none.
    fn lift_anim(&mut self, id: u64) -> Option<LiftAnim>;
    /// `animationState.speed` (and `time` when given) =, then `vehicleLiftAnim.Play()`.
    fn lift_anim_play(&mut self, id: u64, speed: f32, time: Option<f32>);
    /// `gameObject.activeSelf` (a server garage is active).
    fn active_self(&mut self, _id: u64) -> bool {
        true
    }
    /// `animationState.time =` (speed kept), then `vehicleLiftAnim.Play()`.
    fn lift_anim_snap(&mut self, id: u64, time: f32);
}

/// port: ModularCarGarage.get_PlayerObstructingLift
pub fn player_obstructing_lift(io: &Io, id: u64) -> bool {
    io.n(id).has(RESERVED10)
}

/// port: ModularCarGarage.get_carOccupant
pub fn car_occupant(env: &mut dyn GarageEnv, id: u64, g: &Garage) -> Option<u64> {
    g.locked_occupant.or_else(|| env.trigger_car(id))
}

/// port: ModularCarGarage.get_HasOccupant
pub fn has_occupant(env: &mut dyn GarageEnv, id: u64, g: &Garage) -> bool {
    car_occupant(env, id, g).is_some_and(|c| env.car_is_fully_spawned(c))
}

fn occupant(env: &mut dyn GarageEnv, id: u64, g: &Garage) -> Option<u64> {
    car_occupant(env, id, g).filter(|&c| env.car_is_fully_spawned(c))
}

/// port: ModularCarGarage.UpdateOccupantMode
pub fn update_occupant_mode(io: &mut Io, env: &mut dyn GarageEnv, id: u64, g: &Garage) {
    traced(io, "ModularCarGarage.UpdateOccupantMode", Some(id), Vec::new, |io| {
        if let Some(car) = occupant(env, id, g) {
            let editable = g.has_editable_occupant && g.vehicle_lift_state == LiftState::Up;
            env.car_set_mode(car, editable, io.n(id).is_on());
        }
    })
}

/// port: ModularCarGarage.OnFlagsChanged — the calls, where vanilla makes them; what UpdateOccupantMode assigns is the
/// host's, once the graph's flags reach the world.
pub fn on_flags_changed(io: &mut Io, id: u64, old: i32) {
    let next = io.n(id).flags;
    traced(io, "ModularCarGarage.OnFlagsChanged", Some(id), || vec![("old", int(old)), ("next", int(next))], |io| {
        traced(io, "ModularCarGarage.UpdateOccupantMode", Some(id), Vec::new, |_| {})
    })
}

/// port: ModularCarGarage.SetOccupantState
pub fn set_occupant_state(io: &mut Io, env: &mut dyn GarageEnv, id: u64, g: &mut Garage, s: Occupant, forced: bool) {
    let Occupant { occupied, editable, driveable, lock } = s;
    traced(io, "ModularCarGarage.SetOccupantState", Some(id), Vec::new, |io| {
        if g.platform_is_occupied == occupied && g.has_editable_occupant == editable && g.has_driveable_occupant == driveable && g.occupant_lock_state == lock && !forced {
            return;
        }
        let had_editable = g.has_editable_occupant;
        (g.platform_is_occupied, g.has_editable_occupant, g.has_driveable_occupant, g.occupant_lock_state) = (occupied, editable, driveable, lock);
        update_occupant_mode(io, env, id, g);
        io.send(id, Send::Update);
        if had_editable != editable {
            // EditableOccupantLeft / EditableOccupantEntered: both RefreshLoot
            g.loot_pending = env.refresh_loot(id);
            if g.loot_pending {
                return;
            }
        }
        refresh_lift_state(io, env, id, g, false);
    })
}

/// port: ModularCarGarage.EditableOccupantEntered
/// port: ModularCarGarage.EditableOccupantLeft
pub fn editable_occupant_changed(env: &mut dyn GarageEnv, id: u64) {
    env.refresh_loot(id);
}

/// port: ModularCarGarage.RefreshLiftState
pub fn refresh_lift_state(io: &mut Io, env: &mut dyn GarageEnv, id: u64, g: &mut Garage, forced: bool) {
    traced(io, "ModularCarGarage.RefreshLiftState", Some(id), Vec::new, |io| {
        let n = io.n(id);
        let up = n.has(OPEN) || n.has(RESERVED9) || (g.has_editable_occupant && !g.has_driveable_occupant);
        move_lift(io, env, id, g, if up { LiftState::Up } else { LiftState::Down }, 0.0, forced);
    })
}

/// port: ModularCarGarage.MoveLift — an inactive garage snaps its anim; else the move is an invoke.
pub fn move_lift(io: &mut Io, env: &mut dyn GarageEnv, id: u64, g: &mut Garage, desired: LiftState, start_delay: f32, forced: bool) {
    traced(io, "ModularCarGarage.MoveLift", Some(id), Vec::new, |io| {
        if g.vehicle_lift_state == desired && !forced {
            return;
        }
        g.vehicle_lift_state = desired;
        update_occupant_mode(io, env, id, g);
        wake_nearby_rigidbodies(env, id);
        if !env.active_self(id) {
            if env.lift_anim(id).is_some() {
                env.lift_anim_snap(id, if desired == LiftState::Up { 1.0 } else { 0.0 });
            }
            return;
        }
        let name = if desired == LiftState::Up { MOVE_LIFT_UP } else { MOVE_LIFT_DOWN };
        io.invoke_in(id, name, start_delay);
    })
}

/// port: ModularCarGarage.MoveLiftUp — `lift_move_time`: `liftMoveTime`.
pub fn move_lift_up(env: &mut dyn GarageEnv, id: u64, lift_move_time: f32) {
    if let Some(a) = env.lift_anim(id) {
        env.lift_anim_play(id, a.length / lift_move_time, None);
    }
}

/// port: ModularCarGarage.MoveLiftDown — a stopped lift away from `downPos` restarts from the top.
pub fn move_lift_down(env: &mut dyn GarageEnv, id: u64, lift_move_time: f32) {
    let Some(a) = env.lift_anim(id) else { return };
    let speed = a.length / lift_move_time;
    // Vector3.Distance: f32 component differences, then `magnitude`'s Mono double sum
    let d = rsf_physics::v3(a.lift_pos[0] - a.down_pos[0], a.lift_pos[1] - a.down_pos[1], a.lift_pos[2] - a.down_pos[2]);
    let far = rsf_unity::unity::magnitude(d) > 0.01;
    let time = (!a.is_playing && far).then_some(1.0);
    env.lift_anim_play(id, -speed, time);
}

/// port: ModularCarGarage.WakeNearbyRigidbodies — 7 m, Vehicle_Detailed | Vehicle_World.
pub fn wake_nearby_rigidbodies(env: &mut dyn GarageEnv, id: u64) {
    env.wake_rigidbodies(id, 7.0, 34816);
}

/// port: ModularCarGarage.UpdateCarOccupant
pub fn update_car_occupant(io: &mut Io, env: &mut dyn GarageEnv, id: u64, g: &mut Garage) {
    traced(io, "ModularCarGarage.UpdateCarOccupant", Some(id), Vec::new, |io| match occupant(env, id, g) {
        Some(car) => {
            let near = env.car_lift_sqr_distance(id, car) < 1.0;
            let editable = near && env.car_could_be_edited(car) && !player_obstructing_lift(io, id);
            let driveable = env.car_is_complete(car);
            let lock = match env.car_lock(car) {
                (false, _) => OccupantLock::CannotHaveLock,
                (true, false) => OccupantLock::NoLock,
                (true, true) => OccupantLock::HasLock,
            };
            set_occupant_state(io, env, id, g, Occupant { occupied: true, editable, driveable, lock }, false);
        }
        None => set_occupant_state(io, env, id, g, Occupant::NONE, false),
    })
}

/// port: ModularCarGarage.GrabOccupant
pub fn grab_occupant(env: &mut dyn GarageEnv, g: &mut Garage, car: Option<u64>) {
    if let Some(c) = car {
        g.locked_occupant = Some(c);
        env.car_physics(c, false);
    }
}

/// port: ModularCarGarage.ReleaseOccupant
pub fn release_occupant(env: &mut dyn GarageEnv, id: u64, g: &mut Garage) {
    let Some(car) = occupant(env, id, g) else { return };
    env.car_set_mode(car, false, false);
    if let Some(c) = g.locked_occupant.take() {
        env.car_physics(c, true);
    }
}

/// port: ModularCarGarage.StopChassisDestroy
pub fn stop_chassis_destroy(io: &mut Io, id: u64) {
    traced(io, "ModularCarGarage.StopChassisDestroy", Some(id), Vec::new, |io| {
        if io.is_invoking(id, FINISH_DESTROYING_CHASSIS) {
            io.cancel_invoke(id, FINISH_DESTROYING_CHASSIS);
        }
        set_destroying_chassis(io, id, false);
    })
}

/// port: ModularCarGarage.RPC_StartDestroyingChassis — past its car's `HasAnyModules`.
pub fn start_destroying_chassis(io: &mut Io, id: u64) {
    io.invoke_in(id, FINISH_DESTROYING_CHASSIS, TIME_TO_DESTROY_CHASSIS);
    set_destroying_chassis(io, id, true);
}

/// `Flag_DestroyingChassis`.
pub fn set_destroying_chassis(io: &mut Io, id: u64, on: bool) {
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED6, on));
}

/// `Flag_EnteringKeycode`.
pub fn set_entering_keycode(io: &mut Io, id: u64, on: bool) {
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED9, on));
}

/// port: ModularCarGarage.ServerInit — after the base's; `magnetSnap` is the host's.
pub fn server_init(io: &mut Io, env: &mut dyn GarageEnv, id: u64, g: &mut Garage) {
    traced(io, "ModularCarGarage.ServerInit", Some(id), Vec::new, |io| {
        g.magnet_snap = true;
        crate::device::cable::garage_refresh_on_off_state(io, id);
        set_occupant_state(io, env, id, g, Occupant::NONE, true);
        refresh_lift_state(io, env, id, g, true);
    })
}

/// FixedUpdate's `Flag_PlayerObstructing` (`any`: `playerTrigger.HasAnyContents`).
pub fn update_player_obstructing(io: &mut Io, id: u64, any: bool) {
    if player_obstructing_lift(io, id) != any {
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED10, any));
    }
}

/// port: ModularCarGarage.FixedUpdate
pub fn fixed_update(io: &mut Io, env: &mut dyn GarageEnv, id: u64, g: &mut Garage) {
    if !g.magnet_snap {
        return;
    }
    if g.has_player_trigger {
        let any = env.player_trigger_has_any_contents(id);
        update_player_obstructing(io, id, any);
    }
    update_car_occupant(io, env, id, g);
    if !g.loot_pending {
        hold_occupant(io, env, id, g);
    }
}

/// FixedUpdate past UpdateCarOccupant.
pub fn hold_occupant(io: &mut Io, env: &mut dyn GarageEnv, id: u64, g: &mut Garage) {
    let car = occupant(env, id, g);
    match car {
        Some(c) if env.car_could_be_edited(c) && env.car_speed(c) <= 1.0 => {
            if io.n(id).has(ON) || !env.car_is_complete(c) {
                if g.locked_occupant.is_none() && !env.car_is_kinematic(c) {
                    let t = env.trigger_car(id);
                    grab_occupant(env, g, t);
                }
                let c = car_occupant(env, id, g).unwrap_or(c);
                env.magnet_snap(id, c);
            }
            let c = car_occupant(env, id, g).unwrap_or(c);
            if let (false, true) = env.car_lock(c) {
                env.car_remove_lock(c);
            }
        }
        Some(c) if env.car_is_kinematic(c) => release_occupant(env, id, g),
        _ => {}
    }
    if let Some(c) = occupant(env, id, g)
        && io.n(id).has(RESERVED6)
        && env.car_has_any_modules(c)
    {
        stop_chassis_destroy(io, id);
    }
}
