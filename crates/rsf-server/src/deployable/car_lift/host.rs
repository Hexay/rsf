//! `rsf_io::garage`'s [`GarageEnv`] over the live world: the lift's trigger, platform and magnet, and the car on it
//! (`vehicle::modular_car::lift_hold`).

use bevy_ecs::prelude::*;
use rsf_io::garage::{Garage, GarageEnv, LiftAnim};
use rsf_io::graph::Io;
use rsf_physics::{QueryFilter, Vec3, Volume, v3};
use rsf_unity::unity;

use super::{CarLift, platform};
use crate::entity::bounds::{position, rotation_of};
use crate::entity::{NetId, networkable_port};
use crate::io::plugin_hooks::ScopeWorld;
use crate::physics::Physics;
use crate::vehicle::engine::Engine;
use crate::vehicle::modular_car::{lift_hold, lock};

/// `Time.fixedDeltaTime`.
const FIXED_DT: f32 = 0.0625;

pub struct LiftHost<'w> {
    pub world: ScopeWorld<'w>,
    pub e: Entity,
}

/// `f` on the graph and the lift's fields, which are stored back before the graph's flags reach the world.
pub fn with_lift<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut Io, &mut LiftHost, u64, &mut Garage) -> R) -> Option<R> {
    let id = crate::io::node_id(world, e)?;
    let mut garage = world.get::<CarLift>(e)?.garage.clone();
    Some(crate::io::with_io_world(world, false, |io, world| {
        let mut host = LiftHost { world, e };
        let r = f(io, &mut host, id, &mut garage);
        if let Some(mut l) = host.world.get().get_mut::<CarLift>(e) {
            l.garage = garage;
        }
        r
    }))
}

impl LiftHost<'_> {
    fn on_car<R: Default>(&mut self, car: u64, f: impl FnOnce(&mut World, Entity) -> R) -> R {
        let mut w = self.world.get();
        let Some(e) = networkable_port::find(&w, NetId(car)) else { return R::default() };
        f(&mut w, e)
    }

    fn lift<R>(&mut self, f: impl FnOnce(&mut CarLift) -> R) -> Option<R> {
        let mut w = self.world.get();
        w.get_mut::<CarLift>(self.e).map(|mut l| f(&mut l))
    }
}

impl GarageEnv for LiftHost<'_> {
    fn trigger_car(&mut self, _id: u64) -> Option<u64> {
        let car = self.lift(|l| l.trigger_car)??;
        let w = self.world.get();
        w.get::<crate::entity::Networkable>(car).map(|n| n.id.0)
    }
    fn car_is_fully_spawned(&mut self, car: u64) -> bool {
        self.on_car(car, |w, c| networkable_port::is_fully_spawned(w, c))
    }
    fn car_set_mode(&mut self, car: u64, in_editable_location: bool, immune_to_decay: bool) {
        self.on_car(car, |w, c| lift_hold::set_mode(w, c, in_editable_location, immune_to_decay));
    }
    fn car_lift_sqr_distance(&mut self, _id: u64, car: u64) -> f32 {
        let snap = platform::snap_pose(&self.world.get(), self.e);
        let at = self.on_car(car, |w, c| position(w, c));
        match (at, snap) {
            (Some(p), Some((s, _))) => unity::sqr_magnitude(unity::sub_v(p, s)),
            _ => f32::INFINITY,
        }
    }
    fn car_could_be_edited(&mut self, car: u64) -> bool {
        self.on_car(car, lift_hold::could_be_edited)
    }
    fn car_is_complete(&mut self, car: u64) -> bool {
        self.on_car(car, |w, c| lift_hold::is_complete(w, c))
    }
    fn car_speed(&mut self, car: u64) -> f32 {
        self.on_car(car, |w, c| crate::vehicle::hurt_tick::speed(w, c))
    }
    fn car_is_kinematic(&mut self, car: u64) -> bool {
        self.on_car(car, |w, c| lift_hold::is_kinematic(w, c))
    }
    fn car_has_any_modules(&mut self, car: u64) -> bool {
        self.on_car(car, |w, c| !crate::vehicle::attached_modules::attached(w, c).is_empty())
    }
    fn car_lock(&mut self, car: u64) -> (bool, bool) {
        self.on_car(car, |w, c| (lift_hold::can_have_a_lock(w, c), lock::has_a_lock(w, c)))
    }
    fn car_remove_lock(&mut self, car: u64) {
        self.on_car(car, lock::remove_lock);
    }
    fn car_physics(&mut self, car: u64, enabled: bool) {
        self.on_car(car, if enabled { lift_hold::enable_physics } else { lift_hold::disable_physics });
    }

    /// `MagnetSnap.FixedUpdate` with its `PositionTarget`.
    fn magnet_snap(&mut self, _id: u64, car: u64) {
        let e = self.e;
        let Some(prev) = self.lift(|l| l.prev_snap) else { return };
        let Some((snap, snap_q)) = platform::snap_pose(&self.world.get(), e) else { return };
        self.on_car(car, |w, c| {
            // a replay's pinned car follows its recorded track
            let Some(at) = position(w, c).filter(|_| w.get::<Engine>(c).is_some()) else { return };
            let (p, q) = snap_step((at, rotation_of(w, c)), (snap, snap_q), prev);
            crate::item_physics::pose_write::write(w, c, p, q);
        });
        // `snapLocation.hasChanged` is set by every move of the platform, so `prev` is its place at the last call
        self.lift(|l| l.prev_snap = snap);
    }
    fn player_trigger_has_any_contents(&mut self, _id: u64) -> bool {
        self.lift(|l| l.player_inside).unwrap_or(false)
    }
    /// A looter's panel opens and closes through the world's flags: `fixed_update` does it.
    fn refresh_loot(&mut self, _id: u64) -> bool {
        self.lift(|l| !l.looting.is_empty()).unwrap_or(false)
    }

    /// TODO(exact): only cars and bikes sleep in the PhysX scene as vehicles here; the other rigidbodies aren't woken.
    fn wake_rigidbodies(&mut self, _id: u64, radius: f32, mask: i32) {
        let mut w = self.world.get();
        let Some(center) = position(&w, self.e) else { return };
        let owners = w.resource::<Physics>().world.overlap_owners(&Volume::Sphere { center, radius }, &QueryFilter::mask(mask));
        for id in owners {
            if let Some(car) = networkable_port::find(&w, NetId(id)).and_then(|o| crate::vehicle::car_body_live::car_above(&w, o)) {
                lift_hold::wake(&mut w, car);
            }
        }
    }
    fn lift_anim(&mut self, _id: u64) -> Option<LiftAnim> {
        let w = self.world.get();
        let length = platform::def(&w, self.e)?.length;
        let is_playing = w.get::<CarLift>(self.e)?.anim.playing;
        let p = platform::lift_position(&w, self.e)?;
        // PreProcess assigns `downPos` on the prefab only: private, so an instance's is zero
        Some(LiftAnim { length, is_playing, lift_pos: [p.x, p.y, p.z], down_pos: [0.0; 3] })
    }
    fn lift_anim_play(&mut self, _id: u64, speed: f32, time: Option<f32>) {
        self.lift(|l| {
            l.anim.speed = speed;
            l.anim.time = time.unwrap_or(l.anim.time);
            l.anim.playing = true;
        });
    }
    fn lift_anim_snap(&mut self, _id: u64, time: f32) {
        self.lift(|l| (l.anim.time, l.anim.playing) = (time, true));
    }
}

/// One MagnetSnap step of `car` (position, rotation) towards `snap`, which was at `prev` on the last one.
pub fn snap_step(car: (Vec3, rsf_physics::Quat), snap: (Vec3, rsf_physics::Quat), prev: Vec3) -> (Vec3, rsf_physics::Quat) {
    let ((mut p, mut q), (snap_p, mut want)) = (car, snap);
    let forward = v3(0.0, 0.0, 1.0);
    if unity::angle_v(unity::rotate(q, forward), unity::rotate(want, forward)) > 90.0 {
        want = unity::mul(want, unity::euler(v3(0.0, 180.0, 0.0)));
    }
    if !unity::eq_v(p, snap_p) {
        p = unity::add_v(p, unity::sub_v(snap_p, prev));
        p = unity::move_towards_v(p, snap_p, FIXED_DT);
    }
    if !unity::eq(q, want) {
        q = unity::rotate_towards(q, want, 40.0 * FIXED_DT);
    }
    (p, q)
}
