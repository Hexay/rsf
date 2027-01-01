//! `MagnetCrane`'s model ([`model`], its ServerInit and Load), the fixed tick over
//! `rsf_vehicle::crane_port` and the state its Save writes (`vehicle::crane_params::save`).
//! Ours ports no magnet.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_vehicle::crane_port::{Crane, CraneTickEnv, crane_vehicle_fixed_update};
use rsf_vehicle::math::V3;
use rsf_vehicle::env::Env;
use rsf_vehicle::{Kind, Vehicle, flags};

use super::Engine;
use super::env::WorldEnv;
use crate::vehicle::crane_unsimulated;

/// `junkyardcrane.return`
const RETURN_MESSAGE: (&str, &str) = ("junkyardcrane.return", "Return to the Junkyard. Excessive damage will occur.");
const RED_NORMAL: i32 = 1;

fn arr(p: PVec3) -> V3 {
    [p.x, p.y, p.z]
}

fn real_time(world: &World) -> f32 {
    crate::sim::real_time(world, crate::determinism::start::time(world))
}

/// port: MagnetCrane.ServerInit — `spawnOrigin`, `lastDrivenTime`, the prefab's tuning; and
/// MagnetCrane.Load's `yaw`/`arm1`/`arm2` from a restored record.
#[crate::probe::hit]
pub fn model(world: &World, e: Entity, idle_fuel_per_sec: f32, max_fuel_per_sec: f32) -> Crane {
    let f = crate::vehicle::prefab(world, e).and_then(|p| p.fields.vehicle.as_ref()?.crane).unwrap_or_default();
    let mut c = Crane {
        spawn_origin: arr(crate::entity::bounds::world_frame(world, e).0),
        last_driven_time: real_time(world),
        arm1_speed: f.arm1_speed,
        arm2_speed: f.arm2_speed,
        turn_yaw_speed: f.turn_yaw_speed,
        max_distance_from_origin: f.max_distance_from_origin,
        idle_fuel_per_sec,
        max_fuel_per_sec,
        ..Default::default()
    };
    if let Some(s) = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.crane.as_ref()) {
        (c.yaw_state, c.extension_arm_state, c.raise_arm_state) = (s.yaw, s.arm1, s.arm2);
    }
    c
}

/// `(yaw, arm1, arm2)`
type Arms = (f32, f32, f32);
/// CarPhysics' tank throttles, `(left, right)`
type Treads = (f32, f32);

/// The state `MagnetCrane.Save` writes.
pub fn saved_state(world: &World, e: Entity) -> Option<(Arms, Treads)> {
    let v = &world.get::<Engine>(e)?.0;
    let treads = v.car.physics.as_ref().map_or((0.0, 0.0), |p| (p.tank_throttle_left, p.tank_throttle_right));
    (v.kind == Kind::Crane).then_some(((v.crane.yaw_state, v.crane.extension_arm_state, v.crane.raise_arm_state), treads))
}

/// port: MagnetCrane.VehicleFixedUpdate — with BaseVehicle's parts that read no model.
#[crate::probe::hit]
pub fn vehicle_fixed_update(world: &mut World, e: Entity) {
    crate::vehicle::clipping::vehicle_fixed_update(world, e);
    crate::vehicle::base_vehicle::owner::check_safe_area(world, e);
    super::with_engine(world, e, base_fixed_update);
    if crate::vehicle::ground_damage::deal(world, e) {
        super::with_engine(world, e, fixed_update);
    }
}

/// GroundVehicle's part, whose damage falls before the crane heals itself in the same tick.
fn base_fixed_update(env: &mut WorldEnv, v: &mut Vehicle) {
    rsf_vehicle::base::stationary_scope(env, v, false);
    v.crane.prev_sleeping = crane_unsimulated::asleep(env.world, env.e, &v.crane).unwrap_or(false);
    let velocity = arr(crane_unsimulated::velocity(env.world, env.e));
    let (mut cached, mut next) = (v.crane.velocity, v.crane.next_collision_damage_time);
    v.ground.due = rsf_vehicle::ground_tick::ground_vehicle_fixed_update(env, v, velocity, &mut cached, &mut next);
    (v.crane.velocity, v.crane.next_collision_damage_time) = (cached, next);
    if v.ground.due {
        v.crane.damage_queued = 0;
    }
}

/// The tick on `v`'s crane; its `FlagsUpdateScope` closes at the end.
fn fixed_update(env: &mut WorldEnv, v: &mut Vehicle) {
    let (mut c, id) = (v.crane, v.id);
    let mut t = Tick { env, v, scope: None };
    crane_vehicle_fixed_update(&mut t, id, &mut c);
    if let Some((old, on, off)) = t.scope {
        t.env.flags_scope(t.v, old, on, off);
    }
    c.body = v.crane.body;
    v.crane = c;
}

struct Tick<'a, 'w> {
    env: &'a mut WorldEnv<'w>,
    v: &'a mut Vehicle,
    /// The open scope: `(flags at open, set, cleared)`.
    scope: Option<(i32, i32, i32)>,
}

impl Tick<'_, '_> {
    fn world(&mut self) -> &mut World {
        self.env.world
    }

    fn e(&self) -> Entity {
        self.env.e
    }
}

impl CraneTickEnv for Tick<'_, '_> {
    /// [`base_fixed_update`] ran it.
    fn base_vehicle_fixed_update(&mut self, _ent: u64, _c: &mut Crane) {}

    #[cfg(feature = "physx")]
    fn blend_inertia_tensor(&mut self, _ent: u64, custom: V3) {
        crate::vehicle::crane_body::blend_inertia_tensor(self.env.world, self.env.e, self.v, custom);
    }

    #[cfg(not(feature = "physx"))]
    fn blend_inertia_tensor(&mut self, _ent: u64, _custom: V3) {}

    fn realtime(&mut self) -> f32 {
        real_time(self.env.world)
    }

    fn fixed_dt(&mut self) -> f32 {
        crate::item_physics::FIXED_DT
    }

    fn car_physics_fixed_update(&mut self, _ent: u64) {
        #[cfg(feature = "physx")]
        if crate::item_physics::physx::cars::state(self.env.world, self.env.e).is_some() {
            crate::vehicle::car_px::fixed_update(self.env, self.v);
            return;
        }
        crane_unsimulated::fixed_update(self.env, self.v);
    }

    fn sync_sleeping_collider(&mut self, _ent: u64) {
        #[cfg(feature = "physx")]
        crate::vehicle::crane_body::sync_sleeping_collider(self.env.world, self.env.e, self.v);
    }

    fn terrain_handler_fixed_update(&mut self, _ent: u64) {
        rsf_vehicle::terrain::fixed_update(self.env, self.v);
    }

    fn is_on(&mut self, _ent: u64) -> bool {
        self.v.flags & flags::ON != 0
    }

    // TODO(exact): BaseMagnet.HasConnectedObject (ours ports no magnet attach).
    fn magnet_has_connected_object(&mut self, _ent: u64) -> bool {
        false
    }

    // TODO(exact): BaseMagnet.IsMagnetOn (ours ports no magnet toggle: never on).
    fn magnet_is_on(&mut self, _ent: u64) -> bool {
        false
    }

    fn tick_fuel(&mut self, _ent: u64, per_sec: f32) {
        rsf_vehicle::engine::tick_fuel(self.env, self.v, per_sec);
    }

    fn check_engine_state(&mut self, _ent: u64) {
        rsf_vehicle::engine::check_engine_state(self.env, self.v);
    }

    // OnTriggers follow the ON flag where they're read: vehicle::hurt_volume.
    fn set_on_triggers(&mut self, _ent: u64, _on: bool) {}

    fn up(&mut self, _ent: u64) -> V3 {
        let (_, q) = crate::entity::bounds::world_frame(self.env.world, self.env.e);
        arr(q.rotate(rsf_physics::v3(0.0, 1.0, 0.0)))
    }

    fn position(&mut self, _ent: u64) -> V3 {
        arr(crate::entity::bounds::world_frame(self.env.world, self.env.e).0)
    }

    fn kill_gib(&mut self, _ent: u64) {
        let e = self.e();
        crate::entity::kill::kill_mode(self.world(), e, rsf_net::DestroyMode::GIB);
    }

    fn driver(&mut self, ent: u64) -> Option<u64> {
        self.env.driver(ent)
    }

    fn show_return_toast(&mut self, player: u64) {
        let Some(p) = self.env.ent(player) else { return };
        crate::base::toast(self.world(), p, RED_NORMAL, RETURN_MESSAGE);
    }

    fn max_health(&mut self, _ent: u64) -> f32 {
        crate::combat::max_health::max_health(self.env.world, self.env.e)
    }

    fn health_fraction(&mut self, _ent: u64) -> f32 {
        crate::combat::health_port::health_fraction(self.env.world, self.env.e)
    }

    fn seconds_since_attacked(&mut self, _ent: u64) -> f32 {
        crate::combat::hurt::seconds_since_attacked(self.env.world, self.env.e)
    }

    fn hurt_self(&mut self, _ent: u64, amount: f32) {
        let e = self.e();
        let world = self.world();
        let at = crate::entity::bounds::position(world, e).unwrap_or(PVec3::ZERO);
        let generic = crate::truth::fields::damage_type("Generic").unwrap_or(0);
        let mut info = crate::combat::hit::HitInfo::new_damage(Some(e), e, generic, amount, at, PVec3::ZERO);
        info.use_protection = false;
        if crate::combat::structure::hurt(world, e, &mut info) == crate::combat::hurt::Outcome::Died {
            crate::melee::on_died(world, e, &info);
        }
    }

    fn heal(&mut self, _ent: u64, amount: f32) {
        let e = self.e();
        crate::metabolism::update::heal(self.world(), e, amount);
    }

    fn run_self_damage_effect(&mut self, pos: V3) {
        let e = self.e();
        let world = self.world();
        let Some(path) = crate::vehicle::prefab(world, e)
            .and_then(|p| p.fields.vehicle.as_ref()?.effects.iter().find(|(k, _)| k == "selfDamageEffect").map(|(_, p)| p.clone()))
        else {
            return;
        };
        crate::combat::effects::run_at(world, &path, rsf_physics::v3(pos[0], pos[1], pos[2]), rsf_physics::v3(0.0, 1.0, 0.0), 0);
    }

    // TODO(exact): BaseMagnet's transform (ours ports no magnet).
    fn magnet_position(&mut self, ent: u64) -> V3 {
        self.position(ent)
    }

    // BaseMagnet.SetMagnetEnabled(false) on a magnet that's never on returns before any change.
    fn magnet_disable(&mut self, _ent: u64) {}

    // TODO(exact): GamePhysics.CheckOBB(Magnet.GetConnectedOBB(0.75f), …) (no attached object).
    fn magnet_connected_obb_blocked(&mut self, _ent: u64) -> bool {
        false
    }

    fn scope_set_flag(&mut self, _ent: u64, flag: i32, on: bool) {
        let (_, set, clear) = self.scope.get_or_insert((self.v.flags, 0, 0));
        if on {
            (*set, *clear) = (*set | flag, *clear & !flag);
        } else {
            (*set, *clear) = (*set & !flag, *clear | flag);
        }
    }

    // TODO(exact): MagnetCrane.UpdateAnimator (the arm colliders: vehicle::crane_colliders).
    fn update_animator(&mut self, _ent: u64, _dt: f32) {}

    // TODO(exact): BaseMagnet.MagnetThink (ours ports no magnet).
    fn magnet_think(&mut self, _ent: u64, _dt: f32) {}
}
