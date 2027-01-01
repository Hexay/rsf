//! What a port asks the engine, and the vector harness's call trace (`rsf_vectors::Trace`).

use rsf_vectors::Trace;
use serde_json::Value;

use crate::Vehicle;

pub trait Env {
    fn trace(&mut self) -> Option<&mut Trace> {
        None
    }
    /// A [`traced`] port's entry into the engine's call trace; by default the bench's [`Env::trace`].
    fn trace_enter(&mut self, f: &str, ent: Option<u64>, args: &[(&'static str, Value)]) {
        if let Some(t) = self.trace() {
            t.enter(f, ent, args);
        }
    }
    /// The matching exit of [`Env::trace_enter`].
    fn trace_exit(&mut self, ret: Option<Value>) {
        if let Some(t) = self.trace() {
            t.exit(ret);
        }
    }
    /// `Time.time`
    fn time(&self) -> f32;
    /// `Time.fixedDeltaTime`
    fn fixed_dt(&self) -> f32;
    /// `UnityEngine.Random.Range(min, max)` on the shared stream.
    fn random_range(&mut self, min: f32, max: f32) -> f32;
    /// [`Env::random_range`] drawn in `site`.
    fn random_range_at(&mut self, _site: &'static str, min: f32, max: f32) -> f32 {
        self.random_range(min, max)
    }
    /// The end of one vanilla call of `site`'s draws (the engine's stream bookkeeping).
    fn random_end_call(&mut self, _site: &'static str) {}
    /// `VehicleTerrainHandler.DoTerrainCheck`'s ray: the hit collider's material name (lowercase)
    /// and its `TreatSnowAsIce` tag; `None`: no hit.
    fn ground_material(&mut self, _ent: u64) -> Option<(String, bool)> {
        None
    }
    /// `rigidBody.IsSleeping()` (a DPV's).
    fn body_asleep(&mut self, _ent: u64) -> bool {
        true
    }
    /// A DPV's `CL_SetFuel(ushort, byte)` to its network group.
    fn client_rpc_fuel(&mut self, _ent: u64, _amount: u16, _ticks: u8) {}
    /// `ClientRPC(NetworkGroup(name), int)`.
    fn client_rpc_i32(&mut self, _ent: u64, _name: &'static str, _arg: i32) {}
    /// `ClientRPC(NetworkGroup(name), int, int)`.
    fn client_rpc_i32_pair(&mut self, _ent: u64, _name: &'static str, _a: i32, _b: i32) {}
    /// `Kayak.IsPlayerHoldingPaddle`: the held entity's item is `OarItem` (paddle).
    fn holding_paddle(&mut self, _player: u64) -> bool {
        false
    }
    /// `BaseVehicle.GetPlayerSeat`: the index in `allMountPoints` of the player's seat.
    fn seat_index(&mut self, _ent: u64, _player: u64) -> Option<usize> {
        None
    }
    /// `BaseVehicle.NumMounted`
    fn num_mounted(&mut self, _ent: u64) -> i32 {
        0
    }
    /// A horse's body and world as this fixed step sees them.
    fn horse_body(&mut self, _ent: u64) -> crate::horse::Body {
        crate::horse::Body::default()
    }
    /// A simulated horse's Rigidbody and WheelCollider: awake and on, or asleep and off.
    fn horse_awake(&mut self, _ent: u64, _awake: bool) {}
    /// The water around a simulated horse's bounds.
    fn horse_water(&mut self, _ent: u64) -> Option<crate::horse_water::Line> {
        None
    }
    /// Damage and falls of a simulated horse and its riders; `v.flags` follow. False once the horse is dead or gone.
    fn horse_harm(&mut self, _v: &mut Vehicle, _harm: crate::horse_harm::Harm) -> bool {
        true
    }
    /// `modifiers.ServerUpdate`: the HorseGallopSpeed value after it and whether they changed.
    fn horse_modifiers(&mut self, _ent: u64) -> Option<(f32, bool)> {
        None
    }
    /// `UpdateDung(fixedDeltaTime)`
    fn horse_dung(&mut self, _ent: u64, _dt: f32) {}
    /// One step's forces on a simulated horse.
    fn horse_drive(&mut self, _ent: u64, _drive: &crate::horse_drive::Drive) {}
    /// `TowingAttachment.FixedUpdate` of a towing horse; false once it let go.
    fn still_towing(&mut self, _ent: u64) -> bool {
        true
    }
    /// A led horse's `inputProvider` `(GetMoveInput, GetSteerInput)`; `None`: its leader is gone, the lead ended.
    fn end_lead_or_inputs(&mut self, _ent: u64) -> Option<(f32, f32)> {
        None
    }
    /// `CLIENT_HorseUpdate(stamina, maxStamina, gait, inputs, normalVariation)` to the group.
    fn client_rpc_horse(&mut self, _ent: u64, _payload: (f32, f32, u8, u8, u8)) {}
    /// The fuel tank's slot 0: `(amount, MaxStackable())`.
    fn fuel_item(&mut self, tank: u64) -> Option<(i32, i32)>;
    /// The vehicle's driver's `[calories, hydration]` as `(value, Fraction())`; `None`: no driver.
    fn driver_food(&mut self, _ent: u64) -> Option<[(f32, f32); 2]> {
        None
    }
    /// `calories.Subtract(calories)`, `hydration.Subtract(hydration)` on the driver: each
    /// attribute's `(before, after)` value.
    fn eat_driver_food(&mut self, _ent: u64, _calories: f32, _hydration: f32) -> Option<[(f32, f32); 2]> {
        None
    }
    /// `Item.UseItem(amount)` on the tank's slot 0; `true` when that used it up (removed it).
    fn use_item(&mut self, tank: u64, amount: i32) -> bool;
    /// One `FlagsUpdateScope` (network update): sets `on`, clears `off`; on a change the engine's
    /// `OnFlagsChanged` dispatch (`crate::on_flags_changed`).
    fn set_flags(&mut self, v: &mut Vehicle, on: i32, off: i32);
    /// [`Env::set_flags`] in `SendNetworkUpdate_Flags` mode: an `EntityFlags` message, no snapshot.
    fn set_flags_only(&mut self, v: &mut Vehicle, on: i32, off: i32) {
        self.set_flags(v, on, off)
    }
    /// `SendNetworkUpdate()` (a snapshot).
    fn send_network_update(&mut self, _ent: u64) {}
    fn invoke(&mut self, ent: u64, method: &'static str, delay: f32);
    fn cancel_invoke(&mut self, ent: u64, method: &'static str);
    /// `ClientRPC(RpcTarget.NetworkGroup(name), arg?)`.
    fn client_rpc(&mut self, ent: u64, name: &'static str, arg: Option<bool>);
    /// `WaterLevel.Test(waterloggedPoint.position, waves, volumes, owner)`.
    fn water_test(&mut self, ent: u64) -> bool;
    /// `BaseBoat.VehicleFixedUpdate`'s `ApplyCorrectionForces` (not `dead`) and thrust on the body.
    fn boat_forces(&mut self, _boat: &mut crate::boat::Boat, _engine_on: bool, _dead: bool) {}
    /// A kayak's stroke on its body (`dir` as `OnPaddled`'s), then a forward one's turn of its velocity.
    fn paddle_stroke(&mut self, _ent: u64, _seat: usize, _dir: i32) {}
    fn paddle_steer(&mut self, _ent: u64) {}
    /// `rigidBody.linearDamping`
    fn set_linear_drag(&mut self, _ent: u64, _drag: f32) {}
    /// `BaseBoat.SkipBoatForcedUpdate`
    fn skips_boat_update(&mut self, _ent: u64) -> bool {
        true
    }
    /// `rigidBody.WakeUp()`, `buoyancy.Wake()` of a boat whose engine starts.
    fn wake_boat(&mut self, _ent: u64) {}
    /// The vehicle's `GetSpeed()` (its rigid body).
    fn speed(&mut self, ent: u64) -> f32;
    fn has_driver(&mut self, ent: u64) -> bool;
    fn is_driver(&mut self, ent: u64, player: u64) -> bool;
    /// `GetPlayerSeatInfo(player)`: the seat and its `isDriver`.
    fn seat_of(&mut self, ent: u64, player: u64) -> Option<(u64, bool)>;
    /// `PlayerHelicopter.IsGrounded()` (wheels or a raycast).
    fn is_grounded(&mut self, _ent: u64) -> bool {
        unimplemented!("PlayerHelicopter.IsGrounded")
    }
    /// `PlayerHelicopter.TryWakeWheels` (`on`) or `SleepWheels`.
    fn heli_wheels(&mut self, _ent: u64, _on: bool) {}
    /// `PlayerHelicopter.MovementUpdate`: its wheels when `grounded`, its flight when `hover`.
    fn heli_movement(&mut self, _heli: &mut crate::heli::Heli, _grounded: bool, _hover: bool) {}
    /// `PlayerHelicopter.ApplyHandbrake` of a grounded helicopter.
    fn heli_handbrake(&mut self, _heli: &mut crate::heli::Heli) {}
    /// `(Dot(up, transform.right), Dot(up, transform.forward))`.
    fn up_dots(&mut self, _ent: u64) -> (f32, f32) {
        unimplemented!("tilt")
    }
    /// `Dot(up, transform.up)` (`IsFlipped`).
    fn up_y(&mut self, _ent: u64) -> f32 {
        unimplemented!("transform.up")
    }
    /// `(Dot(transform.up, up), transform.position.y)` when ours holds the pose; `None` unknown.
    fn lift_pose(&mut self, _ent: u64) -> Option<(f32, f32)> {
        None
    }
    /// `DetermineIfStationary` (a boat's: the body's velocity, else the body asleep; no riders);
    /// `None`: the `Reserved7` flag stays as it is.
    fn stationary(&mut self, _ent: u64) -> Option<bool> {
        None
    }
    /// `(rigidBody.position, rigidBody.rotation)` when ours simulates the body; `None`: `stationary`.
    fn body_pose(&mut self, _ent: u64) -> Option<(crate::math::V3, crate::math::Quat)> {
        None
    }
    /// A balloon's `grounded` and `CanModifyEquipment()`; `None`: `Reserved7`/`Reserved8` stay.
    fn balloon_state(&mut self, _ent: u64) -> Option<(bool, bool)> {
        None
    }
    /// A balloon's `linearVelocity.y` and `!IsSleeping()`.
    fn balloon_motion(&mut self, _ent: u64) -> (f32, bool) {
        (0.0, true)
    }
    fn any_mounted(&mut self, _ent: u64) -> bool {
        unimplemented!("AnyMounted")
    }
    /// `BaseVehicle.DismountAllPlayers`.
    fn dismount_all_players(&mut self, _ent: u64) {
        unimplemented!("DismountAllPlayers")
    }
    /// A submarine's `curSubDepthY` after `UpdateWaterInfo` (water surface over its position).
    fn sub_depth(&mut self, _ent: u64) -> f32 {
        unimplemented!("BaseSubmarine.UpdateWaterInfo")
    }
    /// `BaseSubmarine.VehicleFixedUpdate`'s climb, thrust and rudder on the body ([`crate::sub_drive`]).
    fn sub_forces(&mut self, _sub: &mut crate::sub::Sub, _drive: &crate::sub_drive::SubDrive, _moving_or_on: bool) {}
    /// `DiverPropulsionVehicle.UpdateWaterInfo`, then `rigidBody.linearDamping` for a rider or none; `None`: no body.
    fn dpv_water_and_drag(&mut self, _mounted: bool) -> Option<crate::dpv_drive::DpvWater> {
        None
    }
    /// `DiverPropulsionVehicle.VehicleFixedUpdate`'s forces on the body ([`crate::dpv_drive`]).
    fn dpv_forces(&mut self, _sub: &mut crate::sub::Sub, _drive: &crate::dpv_drive::DpvDrive) {}
    /// `HotAirBalloon.FixedUpdate` from `currentBuoyancy` on, on the body ([`crate::balloon_lift`]).
    fn balloon_forces(&mut self, _balloon: &mut crate::balloon::Balloon, _on: bool) {}
    /// `GetTorpedoContainer()?.inventory.HasAmmo(TORPEDO)`; `None`: no container.
    fn torpedo_ammo(&mut self, _ent: u64) -> Option<bool> {
        None
    }
    /// `buoyancy.submergedFraction > 0.85`; `None`: `Reserved9` stays as it is.
    fn boat_submerged(&mut self, _ent: u64) -> Option<bool> {
        None
    }
    /// `BaseVehicle.RecentlyPushed` (a push within 1 s).
    fn recently_pushed(&mut self, _ent: u64) -> bool {
        false
    }
    /// An Oxide hook on vehicle `ent`; `true`: a plugin returned non-null.
    fn engine_hook(&mut self, _hook: crate::engine::EngineHook, _ent: u64, _player: Option<u64>) -> bool {
        false
    }
    /// `TOD_Sky.Instance.IsNight`
    fn is_night(&mut self) -> bool {
        unimplemented!("TOD_Sky.IsNight")
    }
    /// `GetFlares()`'s net id.
    fn flares_of(&mut self, _ent: u64) -> Option<u64> {
        None
    }
    /// `GetFlares().TryFireFlare()`
    fn try_fire_flare(&mut self, _ent: u64) -> bool {
        unimplemented!("HelicopterFlares.TryFireFlare")
    }
    /// An attack helicopter's `GetTurret().InputTick(gunnerInputState)`: reload, fire, aim (the
    /// engine's); whether it fired.
    fn turret_input_tick(&mut self, _ent: u64, _fire1: bool, _reload: bool, _player: u64) -> bool {
        false
    }
    /// `turret.UpdateAmmoAmounts()`, then `turret.InventoryAmmo`.
    fn turret_inventory_ammo(&mut self, _ent: u64) -> i32 {
        0
    }
    /// An attack helicopter's `GetRockets().TryFireRocket(player)` (the launch is the engine's).
    fn try_fire_attack_rocket(&mut self, _ent: u64, _player: u64) -> bool {
        false
    }
    /// `GetRockets().GetRocketAmount()` of the preferred type.
    fn attack_rocket_amount(&mut self, _ent: u64) -> i32 {
        0
    }
    /// `GetRockets().TryFireFlare()`
    fn try_fire_attack_flare(&mut self, _ent: u64) -> bool {
        false
    }
    /// `ClientRPC(RpcTarget.Player(name, player))`.
    fn client_rpc_player(&mut self, ent: u64, name: &'static str, player: u64) {
        let _ = (ent, name, player);
        unimplemented!("ClientRPC(Player)")
    }
    /// `GetDriver()`'s net id.
    fn driver(&mut self, _ent: u64) -> Option<u64> {
        None
    }
    /// `BasePlayer.InSafeZone()`
    fn in_safe_zone(&mut self, _player: u64) -> bool {
        false
    }
    /// A submarine's `TryFireProjectile(torpedo storage, TORPEDO, torpedoFiringPoint, …, 1, minSpeed)`.
    fn fire_torpedo(&mut self, _ent: u64, _driver: u64, _min_speed: f32) -> bool {
        unimplemented!("BaseMountable.TryFireProjectile")
    }
    /// `BasePlayer.MarkHostileFor()` (default 60 s).
    fn mark_hostile(&mut self, _player: u64) {}
    /// `AttackHelicopter.MarkAllMountedPlayersAsHostile`: every seat's rider.
    fn mark_all_mounted_hostile(&mut self, _ent: u64) {}
    /// `ClientRPC(RpcTarget.NetworkGroup(name), (sbyte)arg)`.
    fn client_rpc_sbyte(&mut self, _ent: u64, _name: &'static str, _arg: i8) {}
    /// A `FlagsUpdateScope` opened at `old` (nested scopes may have dispatched since): sets `on`,
    /// clears `off`, then `OnFlagsChanged(old, now)` and a network update when they differ.
    fn flags_scope(&mut self, v: &mut Vehicle, old: i32, on: i32, off: i32);
    /// A train's track speed the engine pins (the world check's dumps, a replay's body); `None`:
    /// [`crate::complete_train`] integrates it.
    fn pinned_track_speed(&mut self, _ent: u64) -> Option<f32> {
        None
    }
    fn health_fraction(&mut self, _ent: u64) -> f32 {
        1.0
    }
    /// `rigidBody.AddRelativeForce(Vector3.up * velocity, ForceMode.VelocityChange)`
    fn push_up(&mut self, _ent: u64, _velocity: f32) {}
    /// `transform.localEulerAngles.x` (the pose follows the spline: physics side).
    fn pitch(&mut self, _ent: u64) -> f32 {
        unimplemented!("transform.localEulerAngles")
    }
    /// `CompleteTrain.IsAllAsleep` (the bodies' sleep); `None`: the model's own.
    fn train_asleep(&mut self, _ent: u64) -> Option<bool> {
        None
    }
    /// `CompleteTrain.UpdateTick` where the engine keeps the trains itself; `false`: the model's own, of one car.
    fn train_tick(&mut self, _v: &mut Vehicle, _dt: f32) -> bool {
        false
    }
    /// `CompleteTrain.HasAnyCollisions` (the collision triggers' contents).
    fn train_colliding(&mut self, _ent: u64) -> bool {
        false
    }
    /// `CompleteTrain.ApplyCollisionsToTrackSpeed` (trigger contents, other bodies).
    fn train_collisions(&mut self, _v: &mut Vehicle, track_speed: f32) -> f32 {
        track_speed
    }
    /// `CompleteTrain.CheckLinedUpToUnload` (`CoalingTower`): the lined-up car's index or -1.
    fn train_lined_up(&mut self, _ent: u64) -> i32 {
        -1
    }
    /// `TrainCar.FrontTrainCarTick` (moves the wheels along the spline).
    fn train_move(&mut self, _v: &mut Vehicle, _selection: i32, _dt: f32) {}
    /// `CompleteTrain.AnyPlayersOnTrain` (mounted, or in a car's platform `TriggerParent`).
    fn any_players_on_train(&mut self, ent: u64) -> bool {
        self.any_mounted(ent)
    }
    /// `TrainTrackSpline.HasValidHazardWithin` from the front wheels (the spline walk).
    fn train_hazard(&mut self, _ent: u64, _max_dist: f32, _track_speed: f32) -> bool {
        false
    }
}

/// A port fn's return as the probe records it (`None`: void).
pub trait Ret {
    fn ret(&self) -> Option<Value>;
}

impl Ret for () {
    fn ret(&self) -> Option<Value> {
        None
    }
}

impl Ret for bool {
    fn ret(&self) -> Option<Value> {
        Some(Value::Bool(*self))
    }
}

impl Ret for Option<bool> {
    fn ret(&self) -> Option<Value> {
        self.map(Value::Bool)
    }
}

impl Ret for i32 {
    fn ret(&self) -> Option<Value> {
        Some(Value::from(*self))
    }
}

impl Ret for Option<f32> {
    fn ret(&self) -> Option<Value> {
        self.map(rsf_vectors::format::f32_val)
    }
}

impl Ret for f32 {
    fn ret(&self) -> Option<Value> {
        Some(rsf_vectors::format::f32_val(*self))
    }
}

/// `body` as vanilla's `f` on `ent`, entered and left in the trace.
pub fn traced<E: Env + ?Sized, T: Ret>(env: &mut E, f: &str, ent: Option<u64>, args: &[(&'static str, Value)], body: impl FnOnce(&mut E) -> T) -> T {
    env.trace_enter(f, ent, args);
    let r = body(env);
    env.trace_exit(r.ret());
    r
}

/// port: GroundVehicle.GetSpeed — the engine's answer, traced as `ty`'s.
pub fn get_speed(env: &mut dyn Env, f: &'static str, ent: u64) -> f32 {
    traced(env, f, Some(ent), &[], |env| env.speed(ent))
}

/// port: BaseVehicle.HasDriver — the engine's answer, traced.
pub fn has_driver(env: &mut dyn Env, ent: u64) -> bool {
    traced(env, "BaseVehicle.HasDriver", Some(ent), &[], |env| env.has_driver(ent))
}

/// port: BaseVehicle.IsDriver — the engine's answer, traced.
pub fn is_driver(env: &mut dyn Env, ent: u64, player: u64) -> bool {
    traced(env, "BaseVehicle.IsDriver", Some(ent), &[], |env| env.is_driver(ent, player))
}

/// port: VehicleEngineController.IsWaterlogged — `WaterLevel.Test` when the prefab has a
/// `waterloggedPoint`.
pub fn is_waterlogged(env: &mut dyn Env, v: &Vehicle) -> bool {
    v.engine.waterlogged_point && traced(env, "WaterLevel.Test", None, &[], |env| env.water_test(v.id))
}
