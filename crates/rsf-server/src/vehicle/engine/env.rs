//! The engine side of `rsf_vehicle::env::Env` for one vehicle: flags, the fuel tank's slot 0, the
//! clock, per-site draws, invokes, RPCs, the pinned body's speed, seats.

use bevy_ecs::prelude::*;
use rsf_vehicle::Vehicle;
use rsf_vehicle::env::Env;

use crate::base::flags;
use crate::entity::invoke;
use crate::entity::Networkable;

pub struct WorldEnv<'w> {
    pub world: &'w mut World,
    pub e: Entity,
    /// The containers `InventoryEnv::create_container` made, by id (index); the caller takes them.
    pub containers: Vec<crate::item::ItemContainer>,
    /// The `+rsf.trace` records of the `traced` ports in flight (`trace_enter`).
    traced: Vec<Option<crate::probe::Call>>,
}

impl<'w> WorldEnv<'w> {
    pub fn new(world: &'w mut World, e: Entity) -> Self {
        Self { world, e, containers: Vec::new(), traced: Vec::new() }
    }
}

impl Env for WorldEnv<'_> {
    fn trace_enter(&mut self, f: &str, ent: Option<u64>, args: &[(&'static str, serde_json::Value)]) {
        let call = crate::probe::open_bridged(f, |s| {
            s.ent = ent;
            s.v.extend(args.iter().map(|(k, v)| (*k, crate::probe::V::Json(v.clone()))));
        });
        self.traced.push(call);
    }

    fn trace_exit(&mut self, ret: Option<serde_json::Value>) {
        let call = self.traced.pop().flatten();
        crate::probe::exit(call, || ret.map(crate::probe::V::Json));
    }

    fn time(&self) -> f32 {
        crate::determinism::start::time(self.world)
    }

    fn fixed_dt(&self) -> f32 {
        crate::item_physics::FIXED_DT
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::range(self.world, "EntityFuelSystem.HasFuel", min, max)
    }

    fn random_range_at(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(self.world, site, min, max)
    }

    fn random_end_call(&mut self, site: &'static str) {
        crate::rand::end_call(self.world, site);
    }

    fn ground_material(&mut self, _ent: u64) -> Option<(String, bool)> {
        super::ground::ground_material(self.world, self.e)
    }

    fn fuel_item(&mut self, tank: u64) -> Option<(i32, i32)> {
        super::fuel_env::fuel_item(self.world, self.ent(tank)?)
    }

    fn driver_food(&mut self, _ent: u64) -> Option<[(f32, f32); 2]> {
        super::human::food(self.world, self.e)
    }

    fn eat_driver_food(&mut self, _ent: u64, calories: f32, hydration: f32) -> Option<[(f32, f32); 2]> {
        super::human::eat(self.world, self.e, calories, hydration)
    }

    fn pitch(&mut self, _ent: u64) -> f32 {
        super::human::pitch(self.world, self.e)
    }

    fn health_fraction(&mut self, _ent: u64) -> f32 {
        crate::vehicle::conditionals::health_fraction(self.world, self.e)
    }

    #[cfg(feature = "physx")]
    fn push_up(&mut self, _ent: u64, velocity: f32) {
        crate::vehicle::bike_px::push_up(self.world, self.e, velocity);
    }

    fn use_item(&mut self, tank: u64, amount: i32) -> bool {
        self.ent(tank).is_some_and(|t| super::fuel_env::use_item(self.world, self.e, t, amount))
    }

    fn in_safe_zone(&mut self, player: u64) -> bool {
        self.ent(player).is_some_and(|p| crate::world::safe_zone_trigger::in_safe_zone(self.world, p))
    }

    fn set_flags(&mut self, v: &mut Vehicle, on: i32, off: i32) {
        let old = flags::get(self.world, self.e);
        self.scope(v, old, on, off, true);
    }

    fn set_flags_only(&mut self, v: &mut Vehicle, on: i32, off: i32) {
        let old = flags::get(self.world, self.e);
        self.scope(v, old, on, off, false);
    }

    fn flags_scope(&mut self, v: &mut Vehicle, old: i32, on: i32, off: i32) {
        self.scope(v, old, on, off, true);
    }

    fn send_network_update(&mut self, _ent: u64) {
        self.world.entity_mut(self.e).insert(crate::entity::NetworkDirty);
    }

    fn invoke(&mut self, _ent: u64, method: &'static str, delay: f32) {
        if method == rsf_vehicle::train::CHECK_FOR_HAZARDS {
            return super::train::schedule_hazards(self.world, self.e, true);
        }
        if let Some(k) = Self::invoke_of(method) {
            invoke::schedule(self.world, self.e, k, delay);
        }
    }

    fn cancel_invoke(&mut self, _ent: u64, method: &'static str) {
        if method == rsf_vehicle::train::CHECK_FOR_HAZARDS {
            return super::train::schedule_hazards(self.world, self.e, false);
        }
        if let Some(k) = Self::invoke_of(method) {
            invoke::cancel(self.world, self.e, k);
        }
    }

    fn client_rpc_sbyte(&mut self, _ent: u64, name: &'static str, arg: i8) {
        super::net::group_rpc(self.world, self.e, name, vec![arg as u8]);
    }

    fn pinned_track_speed(&mut self, _ent: u64) -> Option<f32> {
        if super::train_move::simulated(self.world, self.e) {
            return None;
        }
        Some(super::dump::pinned_depth(self.world, self.e).unwrap_or_else(|| crate::vehicle::hurt_tick::speed(self.world, self.e)))
    }

    fn train_tick(&mut self, v: &mut Vehicle, dt: f32) -> bool {
        if !super::train_move::simulated(self.world, self.e) {
            return false;
        }
        super::train_tick::update_tick(self.world, self.e, dt);
        super::train_sets::mirror(self.world, self.e, v);
        true
    }

    fn any_players_on_train(&mut self, _ent: u64) -> bool {
        super::train_decay::any_players_on_train(self.world, self.e)
    }

    /// The world check's pinned `Reserved6`; else none (the spline walk is not ported).
    fn train_hazard(&mut self, _ent: u64, _max_dist: f32, _track_speed: f32) -> bool {
        super::dump::pinned_flags(self.world, self.e).is_some_and(|f| f & flags::RESERVED6 != 0)
    }

    fn client_rpc(&mut self, _ent: u64, name: &'static str, arg: Option<bool>) {
        super::net::group_rpc(self.world, self.e, name, arg.map(|b| vec![u8::from(b)]).unwrap_or_default());
    }

    /// At a ground vehicle's `waterloggedPoint`, a helicopter's `waterSample` or the balloon's `engineHeight`; the origin
    /// without truth.
    fn water_test(&mut self, _ent: u64) -> bool {
        let (p, q) = crate::entity::bounds::world_frame(self.world, self.e);
        let field = |f| crate::deployable::ctx::field_point(self.world, self.e, f);
        let local = crate::vehicle::prefab(self.world, self.e).and_then(|i| i.components.waterlogged);
        let local = local.or_else(|| field("waterSample")).or_else(|| field("engineHeight"));
        crate::item_physics::live_water::test(self.world, local.map_or(p, |l| p + q.rotate(l)), true, true, Some(self.e))
    }

    #[cfg(feature = "physx")]
    fn boat_forces(&mut self, boat: &mut rsf_vehicle::boat::Boat, engine_on: bool, dead: bool) {
        crate::item_physics::physx::boat_forces::fixed_update(self.world, self.e, boat, engine_on, dead);
    }

    #[cfg(feature = "physx")]
    fn paddle_stroke(&mut self, _ent: u64, seat: usize, dir: i32) {
        let mounted = self.mounted_count();
        crate::item_physics::physx::kayak::stroke(self.world, self.e, seat, dir, mounted);
    }

    #[cfg(feature = "physx")]
    fn paddle_steer(&mut self, _ent: u64) {
        crate::item_physics::physx::kayak::steer(self.world, self.e);
    }

    #[cfg(feature = "physx")]
    fn set_linear_drag(&mut self, _ent: u64, drag: f32) {
        crate::item_physics::physx::kayak::set_drag(self.world, self.e, drag);
    }

    #[cfg(feature = "physx")]
    fn skips_boat_update(&mut self, _ent: u64) -> bool {
        crate::item_physics::physx::kayak::skips_boat_update(self.world, self.e)
    }

    #[cfg(feature = "physx")]
    fn wake_boat(&mut self, _ent: u64) {
        crate::item_physics::physx::buoyancy::engine_started(self.world, self.e);
    }

    fn speed(&mut self, _ent: u64) -> f32 {
        super::dump::pinned_speed(self.world, self.e).unwrap_or_else(|| crate::vehicle::hurt_tick::speed(self.world, self.e))
    }

    fn engine_hook(&mut self, hook: rsf_vehicle::engine::EngineHook, _ent: u64, player: Option<u64>) -> bool {
        let player = player.and_then(|p| self.ent(p));
        crate::plugins::interact_hooks::engine(self.world, self.e, hook, player)
    }

    fn has_driver(&mut self, _ent: u64) -> bool {
        super::car::has_driver(self.world, self.e)
    }

    fn is_driver(&mut self, ent: u64, player: u64) -> bool {
        self.seat(ent, player).is_some_and(|(_, d)| d)
    }

    fn seat_of(&mut self, ent: u64, player: u64) -> Option<(u64, bool)> {
        let (seat, d) = self.seat(ent, player)?;
        Some((self.world.get::<Networkable>(seat)?.id.0, d))
    }

    /// No body: any wheel rests; without `wheels`, vanilla's raycast (`ground::heli_ray_grounded`).
    fn is_grounded(&mut self, _ent: u64) -> bool {
        #[cfg(feature = "physx")]
        if let Some(wheels) = crate::vehicle::heli_px::grounded_wheels(self.world, self.e) {
            let share = 1.0 / wheels.len() as f32;
            return wheels.iter().filter(|&&on| !on).fold(1.0f32, |n, _| n - share) >= 0.5;
        }
        super::ground::heli_grounded(self.world, self.e)
    }

    #[cfg(feature = "physx")]
    fn heli_wheels(&mut self, _ent: u64, on: bool) {
        crate::vehicle::heli_px::enable_wheels(self.world, self.e, on);
    }

    #[cfg(feature = "physx")]
    fn heli_movement(&mut self, heli: &mut rsf_vehicle::heli::Heli, grounded: bool, hover: bool) {
        crate::vehicle::heli_px::movement_update(self.world, self.e, heli, grounded, hover);
    }

    #[cfg(feature = "physx")]
    fn heli_handbrake(&mut self, heli: &mut rsf_vehicle::heli::Heli) {
        let now = self.time();
        crate::vehicle::heli_px::handbrake(self.world, self.e, heli, now);
    }

    fn up_dots(&mut self, _ent: u64) -> (f32, f32) {
        let (_, q) = crate::entity::bounds::world_frame(self.world, self.e);
        (q.rotate(rsf_physics::v3(1.0, 0.0, 0.0)).y, q.rotate(rsf_physics::v3(0.0, 0.0, 1.0)).y)
    }

    fn up_y(&mut self, _ent: u64) -> f32 {
        let (_, q) = crate::entity::bounds::world_frame(self.world, self.e);
        q.rotate(rsf_physics::v3(0.0, 1.0, 0.0)).y
    }

    fn lift_pose(&mut self, ent: u64) -> Option<(f32, f32)> {
        let y = crate::entity::bounds::world_frame(self.world, self.e).0.y;
        Some((self.up_y(ent), y))
    }

    /// The world check's pinned `Reserved7` (velocity is physics); else as it is.
    /// The pinned `Reserved7`; else a simulated actor's `IsSleeping() && !AnyMounted()`; else an unsimulated bike's.
    fn stationary(&mut self, _ent: u64) -> Option<bool> {
        if let Some(f) = super::dump::pinned_flags(self.world, self.e) {
            return Some(f & flags::RESERVED7 != 0);
        }
        #[cfg(feature = "physx")]
        if let Some(st) = crate::item_physics::physx::cars::state(self.world, self.e) {
            return Some(st.sleeping == 1 && !crate::vehicle::mountable_port::is_mounted(self.world, self.e));
        }
        if let Some(still) = super::train_move::stationary(self.world, self.e) {
            return Some(still);
        }
        if let Some(still) = super::boat::stationary(self.world, self.e) {
            return Some(still);
        }
        // TODO(exact): a live server's unsimulated crane doesn't know (`UnsimulatedBody::asleep` None) and keeps its flag
        let crane = self.world.get::<super::Engine>(self.e).filter(|en| en.0.kind == rsf_vehicle::Kind::Crane);
        if let Some(asleep) = crane.and_then(|en| en.0.crane.body.asleep) {
            return Some(asleep && !crate::vehicle::mountable_port::is_mounted(self.world, self.e));
        }
        // a bike the scene can't hold (sidecar, trike): its Rigidbody starts awake unless a live save had it asleep,
        // and CarPhysics puts it to sleep
        // TODO(exact): unsimulated, so neither PhysX's own sleep nor a push's WakeUp reaches it
        #[cfg(feature = "physx")]
        if self.world.get::<super::Engine>(self.e).is_some_and(|en| en.0.kind == rsf_vehicle::Kind::Bike)
            && !crate::item_physics::physx::actor_pose::saved_asleep(self.world, self.e)
        {
            let asleep = crate::item_physics::physx::wheel_stand_ins::asleep(self.world, self.e);
            return Some(asleep && !crate::vehicle::mountable_port::is_mounted(self.world, self.e));
        }
        None
    }

    /// A simulated car actor's global pose, unless the world check pins `Reserved7`.
    // TODO(exact): an unsimulated car falls back to `stationary` (keeps its flag); vanilla's awake body jitters
    fn body_pose(&mut self, _ent: u64) -> Option<(rsf_vehicle::math::V3, rsf_vehicle::math::Quat)> {
        if super::dump::pinned_flags(self.world, self.e).is_some() {
            return None;
        }
        #[cfg(feature = "physx")]
        if let Some(st) = crate::item_physics::physx::cars::state(self.world, self.e) {
            return Some((st.p, st.q));
        }
        None
    }

    fn balloon_state(&mut self, _ent: u64) -> Option<(bool, bool)> {
        let grounded = self.world.get::<crate::vehicle::balloon_ground::Grounded>(self.e).is_some_and(|g| g.0);
        Some((grounded, crate::vehicle::balloon_equip::can_modify_equipment(self.world, self.e)))
    }

    fn balloon_motion(&mut self, _ent: u64) -> (f32, bool) {
        #[cfg(feature = "physx")]
        if let Some((v, asleep)) = crate::item_physics::physx::push::motion(self.world, self.e) {
            return (v.y, !asleep);
        }
        let v = self.world.get::<crate::vehicle::track::Track>(self.e).and_then(crate::vehicle::track::Track::velocity);
        // Gotcha: nothing lifts an empty balloon: a recorded rise is a contact pushing it out, never in `linearVelocity`
        let lifts = self.world.get::<super::Engine>(self.e).is_some_and(|en| en.0.balloon.inflation > 0.0);
        v.map_or((0.0, false), |v| (if lifts { v.y } else { v.y.min(0.0) }, v != rsf_physics::Vec3::ZERO))
    }

    fn any_mounted(&mut self, _ent: u64) -> bool {
        crate::vehicle::mountable_port::is_mounted(self.world, self.e)
    }

    fn dismount_all_players(&mut self, _ent: u64) {
        // a DPV is its own seat (`BaseMountable.DismountAllPlayers`)
        if crate::deployable::ctx::is(self.world, self.e, "DiverPropulsionVehicle") {
            return crate::vehicle::dismount::dismount_all_players(self.world, self.e);
        }
        crate::vehicle::boat_load::dismount_all_players(self.world, self.e);
    }

    /// The world check's pinned `Reserved6` (a DPV's `IsSleeping() && !AnyMounted()`), else a PhysX body's; else as it is.
    fn body_asleep(&mut self, _ent: u64) -> bool {
        let pinned = super::dump::pinned_flags(self.world, self.e);
        #[cfg(feature = "physx")]
        if pinned.is_none()
            && let Some((_, asleep)) = crate::item_physics::physx::push::motion(self.world, self.e)
        {
            return asleep;
        }
        pinned.map_or_else(|| flags::has(self.world, self.e, flags::RESERVED6), |f| f & flags::RESERVED6 != 0)
    }

    fn client_rpc_fuel(&mut self, _ent: u64, amount: u16, ticks: u8) {
        super::net::set_fuel(self.world, self.e, amount, ticks);
    }

    fn client_rpc_i32(&mut self, _ent: u64, name: &'static str, arg: i32) {
        super::net::group_rpc(self.world, self.e, name, arg.to_le_bytes().to_vec());
    }

    fn client_rpc_i32_pair(&mut self, _ent: u64, name: &'static str, a: i32, b: i32) {
        super::net::group_rpc(self.world, self.e, name, [a.to_le_bytes(), b.to_le_bytes()].concat());
    }

    fn holding_paddle(&mut self, player: u64) -> bool {
        self.paddle_held(player)
    }

    fn seat_index(&mut self, _ent: u64, player: u64) -> Option<usize> {
        self.seat_index_of(player)
    }

    fn num_mounted(&mut self, _ent: u64) -> i32 {
        self.mounted_count()
    }

    /// The world check's pinned depth, else a PhysX body's; without one the flat ocean (level 0, no waves) over it.
    fn sub_depth(&mut self, _ent: u64) -> f32 {
        let depth = super::dump::pinned_depth(self.world, self.e);
        #[cfg(feature = "physx")]
        let depth = depth.or_else(|| crate::item_physics::physx::sub_drive::depth(self.world, self.e));
        depth.unwrap_or_else(|| -crate::entity::bounds::world_frame(self.world, self.e).0.y)
    }

    #[cfg(feature = "physx")]
    fn dpv_water_and_drag(&mut self, mounted: bool) -> Option<rsf_vehicle::dpv_drive::DpvWater> {
        crate::item_physics::physx::dpv_drive::water_and_drag(self.world, self.e, mounted)
    }

    #[cfg(feature = "physx")]
    fn dpv_forces(&mut self, sub: &mut rsf_vehicle::sub::Sub, drive: &rsf_vehicle::dpv_drive::DpvDrive) {
        crate::item_physics::physx::dpv_drive::fixed_update(self.world, self.e, sub, drive);
    }

    #[cfg(feature = "physx")]
    fn balloon_forces(&mut self, balloon: &mut rsf_vehicle::balloon::Balloon, on: bool) {
        crate::item_physics::physx::balloon::fixed_update(self.world, self.e, balloon, on);
    }

    #[cfg(feature = "physx")]
    fn sub_forces(&mut self, sub: &mut rsf_vehicle::sub::Sub, drive: &rsf_vehicle::sub_drive::SubDrive, moving_or_on: bool) {
        crate::item_physics::physx::sub_drive::fixed_update(self.world, self.e, sub, drive, moving_or_on);
    }

    fn torpedo_ammo(&mut self, _ent: u64) -> Option<bool> {
        self.torpedo_listed()
    }

    /// The world check's pinned `Reserved9`, else the PhysX body's; as it is without one.
    fn boat_submerged(&mut self, _ent: u64) -> Option<bool> {
        let pinned = super::dump::pinned_flags(self.world, self.e).map(|f| f & flags::RESERVED9 != 0);
        #[cfg(feature = "physx")]
        let pinned = pinned.or_else(|| crate::item_physics::physx::buoyancy::submerged_fraction(self.world, self.e).map(|s| s > 0.85));
        pinned
    }

    fn recently_pushed(&mut self, _ent: u64) -> bool {
        crate::vehicle::push::recently_pushed(self.world, self.e)
    }

    fn is_night(&mut self) -> bool {
        crate::metabolism::sun::is_night(self.world)
    }

    fn try_fire_flare(&mut self, _ent: u64) -> bool {
        self.flare_loaded()
    }

    fn driver(&mut self, _ent: u64) -> Option<u64> {
        self.driver_id()
    }

    fn fire_torpedo(&mut self, _ent: u64, driver: u64, min_speed: f32) -> bool {
        let d = self.ent(driver);
        super::torpedo::try_fire(self.world, self.e, d, min_speed)
    }

    fn mark_hostile(&mut self, player: u64) {
        if let Some(p) = self.ent(player) {
            crate::combat::state::mark_hostile_for(self.world, p, 60.0);
        }
    }

    fn mark_all_mounted_hostile(&mut self, _ent: u64) {
        for seat in super::car::seats(self.world, self.e) {
            if let Some(p) = crate::vehicle::mount::mounted_on(self.world, seat) {
                crate::combat::state::mark_hostile_for(self.world, p, 60.0);
            }
        }
    }

    fn try_fire_attack_rocket(&mut self, _ent: u64, player: u64) -> bool {
        let (shooter, now) = (self.ent(player), self.time());
        super::rockets::try_fire_rocket(self.world, self.e, shooter, now)
    }

    fn turret_input_tick(&mut self, _ent: u64, fire1: bool, reload: bool, player: u64) -> bool {
        let p = self.ent(player);
        super::turret::input_tick(self.world, self.e, p, fire1, reload)
    }

    fn turret_inventory_ammo(&mut self, _ent: u64) -> i32 {
        super::turret::inventory_ammo(self.world, self.e)
    }

    fn attack_rocket_amount(&mut self, _ent: u64) -> i32 {
        super::rockets::pod_of(self.world, self.e).map_or(0, |(pod, def)| super::rockets::rocket_amount(self.world, pod, &def))
    }

    fn try_fire_attack_flare(&mut self, _ent: u64) -> bool {
        let now = self.time();
        super::rockets::try_fire_flare(self.world, self.e, now)
    }

    fn client_rpc_player(&mut self, _ent: u64, name: &'static str, player: u64) {
        if let Some(p) = self.ent(player) {
            crate::deployable::ctx::rpc_player(self.world, self.e, p, name, crate::deployable::ctx::Args::default());
        }
    }

    #[cfg(feature = "physx")]
    fn still_towing(&mut self, _ent: u64) -> bool {
        let dt = self.fixed_dt();
        crate::vehicle::horse_tow::fixed_update(self.world, self.e, dt)
    }

    fn end_lead_or_inputs(&mut self, ent: u64) -> Option<(f32, f32)> {
        let (speed, dt) = (self.speed(ent), self.fixed_dt());
        crate::vehicle::horse_lead::end_or_inputs(self.world, self.e, speed, dt)
    }

    fn horse_modifiers(&mut self, _ent: u64) -> Option<(f32, bool)> {
        crate::vehicle::horse_meal::update_modifiers(self.world, self.e)
    }

    fn horse_dung(&mut self, _ent: u64, dt: f32) {
        crate::vehicle::horse_meal::update_dung(self.world, self.e, dt);
    }

    fn horse_body(&mut self, _ent: u64) -> rsf_vehicle::horse::Body {
        super::horse::body(self.world, self.e)
    }

    #[cfg(feature = "physx")]
    fn horse_awake(&mut self, _ent: u64, awake: bool) {
        crate::vehicle::horse_px::awake(self.world, self.e, awake);
    }

    #[cfg(feature = "physx")]
    fn horse_water(&mut self, _ent: u64) -> Option<rsf_vehicle::horse_water::Line> {
        crate::vehicle::horse_px::water(self.world, self.e)
    }

    #[cfg(feature = "physx")]
    fn horse_harm(&mut self, v: &mut Vehicle, harm: rsf_vehicle::horse_harm::Harm) -> bool {
        let now = self.time();
        crate::item_physics::physx::horse_collision::harm(self.world, self.e, v, harm, now)
    }

    #[cfg(feature = "physx")]
    fn horse_drive(&mut self, _ent: u64, drive: &rsf_vehicle::horse_drive::Drive) {
        crate::vehicle::horse_px::drive(self.world, self.e, drive);
    }

    fn client_rpc_horse(&mut self, _ent: u64, (stamina, max, gait, inputs, nv): (f32, f32, u8, u8, u8)) {
        super::net::group_rpc(self.world, self.e, "CLIENT_HorseUpdate", [&stamina.to_le_bytes()[..], &max.to_le_bytes(), &[gait, inputs, nv]].concat());
    }
}
