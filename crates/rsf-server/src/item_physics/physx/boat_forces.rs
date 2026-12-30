//! `BaseBoat.VehicleFixedUpdate`'s forces on a boat PhysX holds: the correction forces, then the thrust, before the
//! step's Buoyancy (`buoyancy_cycle`).

use bevy_ecs::prelude::*;
use rsf_physics::rigid::{BodyFrame, force_at_position};
use rsf_physics::{Vec3, v3};
use rsf_unity::arr::{arr, rotate, vec3};
use rsf_unity::unity::transform::{Local, store, world_position};
use rsf_vehicle::boat::Boat;
use rsf_vehicle::boat_port::{BoatCorrectionEnv, CorrectionForceMode, apply_correction_forces};
use rsf_vehicle::boat_tick::BoatDrive;
use rsf_vehicle::math::{Quat, V3};
use rsf_vehicle::pid::PidQuat;

use super::{PhysxBody, Scene};
use crate::item_physics::{FIXED_DT, live_water};
use crate::truth::Prefabs;
use crate::world::ocean_waves::Waves;
use crate::world::water_points;

/// `PxForceMode`
const FORCE: u32 = 0;
const ACCELERATION: u32 = 3;

struct Forces<'w> {
    world: &'w mut World,
    /// The boat's PhysX body and prefab.
    body: u32,
    prefab: u32,
    /// A player boat's own `planeFitPoints` (`CalculateBuoyancy`).
    plane_fit: Option<[V3; 3]>,
}

/// The correction forces and thrust of boat `e`; none for one PhysX doesn't hold.
pub fn fixed_update(world: &mut World, e: Entity, boat: &mut Boat, engine_on: bool, dead: bool) {
    let Some(&PhysxBody::Live { id: body, .. }) = world.get::<PhysxBody>(e) else { return };
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(f) = world.resource::<Prefabs>().get(prefab).and_then(|p| p.fields.vehicle.as_ref()?.boat) else { return };
    let Some(submerged) = world.get_non_send::<Scene>().and_then(|s| Some(s.buoyancy.get(&e)?.submerged)) else { return };
    let plane_fit = world.get_non_send::<Scene>().and_then(|s| Some(s.player_boats.get(&e)?.plane_fit));
    let mut env = Forces { world, body, prefab, plane_fit };
    if !dead {
        let [kp, ki, kd] = f.correction.wave_pid;
        if boat.pid.is_none() {
            boat.pid = PidQuat::new(kp, ki, kd).ok();
        }
        if let Some(pid) = &mut boat.pid
            && let Err(err) = apply_correction_forces(&mut env, 0, &f.correction, pid, &mut [[0.0; 3]; 3], engine_on, submerged, FIXED_DT)
        {
            tracing::warn!("boat {e:?}: {err:?}");
            return;
        }
    }
    if boat.gas_pedal != 0.0 && submerged > 0.3 {
        let drive = BoatDrive { gas_pedal: boat.gas_pedal, steering: boat.steering, steering_scale: f.steering_scale, engine_thrust: f.engine_thrust };
        env.thrust(&drive);
    }
}

pub(super) fn frame(world: &World, body: u32) -> Option<BodyFrame> {
    let s = world.get_non_send::<Scene>()?;
    let (st, com) = (s.world.state(body), s.world.mass_frame(body).com_pose);
    Some(BodyFrame { q: rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]), p: v3(st.p[0], st.p[1], st.p[2]), com: v3(com[0], com[1], com[2]) })
}

impl Forces<'_> {
    fn frame(&self) -> Option<BodyFrame> {
        frame(self.world, self.body)
    }

    fn add(&mut self, force: V3, torque: V3, mode: u32) {
        if let Some(mut s) = self.world.get_non_send_mut::<Scene>() {
            s.world.add_force_torque(self.body, force, torque, mode);
        }
    }

    /// `AddForceAtPosition` at `thrustPoint` while it is in water.
    fn thrust(&mut self, drive: &BoatDrive) {
        let point = self.world.resource::<Prefabs>().field_poses.get(self.prefab, "thrustPoint").map(|p| p.position);
        let (Some(point), Some(frame)) = (point, self.frame()) else { return };
        let q = store(frame.q);
        let level = |position: Vec3, rotation| Local { position, rotation, scale: Vec3::ONE };
        let at = world_position(&[level(frame.p, q), level(point, rsf_physics::Quat::IDENTITY)]);
        if !live_water::water_info_for(self.world, at, true, true, Waves::FixedStep).is_valid {
            return;
        }
        let q = [q.x, q.y, q.z, q.w];
        let force = drive.thrust(rotate(q, [0.0, 0.0, 1.0]), rotate(q, [1.0, 0.0, 0.0]));
        if let Some(f) = force_at_position(&frame, vec3(force), at) {
            self.add(arr(f.force), arr(f.torque), FORCE);
        }
    }
}

impl BoatCorrectionEnv for Forces<'_> {
    fn pose(&mut self, _: u64) -> (V3, Quat) {
        self.frame().map_or(([0.0; 3], [0.0, 0.0, 0.0, 1.0]), |f| {
            let q = store(f.q);
            (arr(f.p), [q.x, q.y, q.z, q.w])
        })
    }

    fn plane_fit_points(&mut self, _: u64) -> Option<[V3; 3]> {
        if self.plane_fit.is_some() {
            return self.plane_fit;
        }
        let all = self.world.resource::<Prefabs>().field_poses.all(self.prefab, "planeFitPoints");
        let [Some(a), Some(b), Some(c)] = all else { return None };
        Some([a, b, c].map(|p| arr(p.position)))
    }

    fn water_level(&mut self, pos: V3) -> f32 {
        water_points::sample(self.world, &[vec3(pos)], Waves::FixedStep)[0].water
    }

    fn linear_velocity(&mut self, _: u64) -> V3 {
        self.world.get_non_send::<Scene>().map_or([0.0; 3], |s| s.world.state(self.body).v)
    }

    fn angular_velocity(&mut self, _: u64) -> V3 {
        self.world.get_non_send::<Scene>().map_or([0.0; 3], |s| s.world.state(self.body).w)
    }

    fn add_force_y(&mut self, _: u64, y: f32, mode: CorrectionForceMode) {
        let mode = match mode {
            CorrectionForceMode::Force => FORCE,
            CorrectionForceMode::Acceleration => ACCELERATION,
        };
        self.add([0.0, y, 0.0], [0.0; 3], mode);
    }

    fn add_torque_acceleration(&mut self, _: u64, t: V3) {
        self.add([0.0; 3], t, ACCELERATION);
    }
}
