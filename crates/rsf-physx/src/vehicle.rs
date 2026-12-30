//! PxVehicleNoDrive over one body (`cpp/vehicle.cpp`): the WheelCollider spike
//! (research/vehicles/car-sim.md § d3). Wheel vectors are in the actor frame, offsets from the centre of mass.

use std::ffi::c_void;

use crate::World;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Wheel {
    pub radius: f32,
    pub width: f32,
    pub mass: f32,
    pub moi: f32,
    pub damping: f32,
    pub spring: f32,
    pub damper: f32,
    pub max_compression: f32,
    pub max_droop: f32,
    pub sprung_mass: f32,
    pub centre: [f32; 3],
    pub susp_dir: [f32; 3],
    pub susp_app: [f32; 3],
    pub tire_app: [f32; 3],
    pub layer_mask: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelOut {
    pub jounce: f32,
    pub spring_force: f32,
    pub tire_friction: f32,
    pub in_air: u32,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub start: [f32; 3],
    pub dir: [f32; 3],
    pub length: f32,
    pub long_dir: [f32; 3],
    pub lat_dir: [f32; 3],
}

/// One wheel's suspension raycast as PxVehicleSuspensionRaycasts issued it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelRay {
    pub start: [f32; 3],
    pub dir: [f32; 3],
    pub length: f32,
    pub layer_mask: u32,
    /// 1: its blocking hit is the terrain's.
    pub on_terrain: u32,
}

/// Per wheel, a hit (point, normal) in place of the raycast's.
pub type Hits = [Option<([f32; 3], [f32; 3])>];

/// The update's result for the actor: in velocity-change mode the new velocities.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct VehicleOut {
    pub lin_vel: [f32; 3],
    pub ang_vel: [f32; 3],
    pub stay_sleeping: u32,
    pub wakeup: u32,
}

unsafe extern "C" {
    fn rsfpx_vehicle_sdk(w: *mut c_void, mode: u32) -> bool;
    fn rsfpx_vehicle_new(w: *mut c_void, body: u32, wheels: *const Wheel, n: u32, flags: u32) -> *mut c_void;
    fn rsfpx_vehicle_reset_sprung_masses(v: *mut c_void, wheels: *const Wheel);
    fn rsfpx_vehicle_rest(v: *mut c_void, body: bool);
    fn rsfpx_vehicle_raycast(v: *mut c_void, out: *mut WheelRay);
    fn rsfpx_vehicle_update(v: *mut c_void, dt: f32, gravity: *const f32, out: *mut WheelOut, vo: *mut VehicleOut, inject: *const f32);
    fn rsfpx_vehicle_free(v: *mut c_void);
    fn rsfpx_vehicle_seed_dyn(v: *mut c_void, words: *const u32, n: u32);
    fn rsfpx_set_body2world(w: *mut c_void, id: u32, qp: *const f32, b2a: *const f32);
    fn rsfpx_set_inverse_mass(w: *mut c_void, id: u32, inv_mass: f32, inv_inertia: *const f32);
    fn rsfpx_store_mass_frame(w: *mut c_void, id: u32, inv_mass: f32, inv_inertia: *const f32, cmass: *const f32);
    fn rsfpx_solver_iterations(w: *mut c_void, id: u32, out: *mut u32);
    fn rsfpx_vehicle_read_dyn(v: *mut c_void, words: *mut u32, n: u32);
    fn rsfpx_vehicle_controls(v: *mut c_void, drive: *const f32, brake: *const f32, steer: *const f32);
    fn rsfpx_sprung_masses(n: u32, offsets: *const f32, com: *const f32, mass: f32, gravity_dir: u32, out: *mut f32) -> bool;
}

/// Stock PxVehicleComputeSprungMasses: `gravity_dir` 0/1/2 = x/y/z. None past PX_MAX_NB_WHEELS (20) wheels.
pub fn sprung_masses(offsets: &[[f32; 3]], com: [f32; 3], mass: f32, gravity_dir: u32) -> Option<Vec<f32>> {
    let mut out = vec![0.0f32; offsets.len()];
    let ok = unsafe { rsfpx_sprung_masses(offsets.len() as u32, offsets.as_ptr().cast(), com.as_ptr(), mass, gravity_dir, out.as_mut_ptr()) };
    ok.then_some(out)
}

/// Borrows its world for every call; drop it before the world.
pub struct Vehicle {
    pub(crate) raw: *mut c_void,
    pub(crate) n: usize,
}

impl World {
    /// `mode` 0: velocity change, 1: acceleration (process-wide, PxVehicleSetUpdateMode).
    pub fn vehicle(&mut self, body: u32, wheels: &[Wheel], sim_flags: u32, mode: u32) -> Option<Vehicle> {
        if !unsafe { rsfpx_vehicle_sdk(self.0, mode) } {
            return None;
        }
        let raw = unsafe { rsfpx_vehicle_new(self.0, body, wheels.as_ptr(), wheels.len() as u32, sim_flags) };
        (!raw.is_null()).then_some(Vehicle { raw, n: wheels.len() })
    }

    /// Body `id`'s body2World (q xyzw, p xyz), and body2Actor if given, written into its core: setGlobalPose and
    /// setCMassLocalPose would round through each other.
    pub fn set_body2world(&mut self, id: u32, qp: [f32; 7], b2a: Option<[f32; 7]>) {
        let ba = b2a.as_ref().map_or(std::ptr::null(), |b| b.as_ptr());
        unsafe { rsfpx_set_body2world(self.0, id, qp.as_ptr(), ba) }
    }

    /// Body `id`'s stored inverse mass and mass-space inverse inertia, unrounded by a reciprocal.
    pub fn set_inverse_mass(&mut self, id: u32, inv_mass: f32, inv_inertia: [f32; 3]) {
        unsafe { rsfpx_set_inverse_mass(self.0, id, inv_mass, inv_inertia.as_ptr()) }
    }

    /// Unity's mass / inertiaTensor / centerOfMass+inertiaTensorRotation setters, given the values they leave stored
    /// (`cmass`: q xyzw normalized, p xyz); the actor's pose stays, its body2World follows.
    pub fn store_mass_frame(&mut self, id: u32, inv_mass: f32, inv_inertia: [f32; 3], cmass: [f32; 7]) {
        unsafe { rsfpx_store_mass_frame(self.0, id, inv_mass, inv_inertia.as_ptr(), cmass.as_ptr()) }
    }

    /// Body `id`'s position and velocity iterations.
    pub fn solver_iterations(&self, id: u32) -> (u32, u32) {
        let mut n = [0; 2];
        unsafe { rsfpx_solver_iterations(self.0, id, n.as_mut_ptr()) };
        (n[0], n[1])
    }

    /// Suspension raycasts + PxVehicleUpdates.
    pub fn vehicle_step(&mut self, v: &mut Vehicle, dt: f32, gravity: [f32; 3], inject: Option<&Hits>) -> (VehicleOut, Vec<WheelOut>) {
        self.vehicle_raycast(v);
        self.vehicle_update(v, dt, gravity, inject)
    }

    /// The suspension raycasts, kept for the next `vehicle_update`.
    pub fn vehicle_raycast(&mut self, v: &mut Vehicle) -> Vec<WheelRay> {
        let mut out = vec![WheelRay::default(); v.n];
        unsafe { rsfpx_vehicle_raycast(v.raw, out.as_mut_ptr()) };
        out
    }

    /// PxVehicleUpdates on the last raycasts. `inject[i]` replaces wheel i's blocking hit, if it has one.
    pub fn vehicle_update(&mut self, v: &mut Vehicle, dt: f32, gravity: [f32; 3], inject: Option<&Hits>) -> (VehicleOut, Vec<WheelOut>) {
        let mut out = vec![WheelOut::default(); v.n];
        let mut vo = VehicleOut::default();
        let flat: Option<Vec<f32>> = inject.map(|h| {
            (0..v.n).flat_map(|i| match h.get(i).copied().flatten() {
                Some((p, n)) => [1.0, p[0], p[1], p[2], n[0], n[1], n[2]],
                None => [0.0; 7],
            }).collect()
        });
        let ip = flat.as_ref().map_or(std::ptr::null(), |f| f.as_ptr());
        unsafe { rsfpx_vehicle_update(v.raw, dt, gravity.as_ptr(), out.as_mut_ptr(), &mut vo, ip) };
        (vo, out)
    }
}

impl Vehicle {
    pub fn wheels(&self) -> usize {
        self.n
    }

    /// As Unity frees a vehicle: its constraints and wheel state go, the body stays as it is.
    pub fn free_state(&mut self) {
        unsafe { rsfpx_vehicle_rest(self.raw, false) }
    }

    /// As Unity makes a vehicle, `PxVehicleNoDrive::setToRestState`: a dynamic body loses its velocity and forces too.
    pub fn renew(&mut self) {
        unsafe { rsfpx_vehicle_rest(self.raw, true) }
    }

    /// WheelCollider.ResetSprungMasses: every wheel's sprung mass, centre and force points from `wheels`; its travel, radius
    /// and moving state stay.
    pub fn reset_sprung_masses(&mut self, wheels: &[Wheel]) {
        assert_eq!(wheels.len(), self.n, "one frame per wheel");
        unsafe { rsfpx_vehicle_reset_sprung_masses(self.raw, wheels.as_ptr()) }
    }

    /// Its first 256 words: the dyn data, then (stock layout) the block's constraint shader data.
    pub fn dyn_words(&mut self) -> [u32; 256] {
        let mut w = [0u32; 256];
        unsafe { rsfpx_vehicle_read_dyn(self.raw, w.as_mut_ptr(), 256) };
        w
    }

    /// Per wheel (motorTorque, brakeTorque, steerAngle in radians). A nonzero drive torque anywhere is PhysX's
    /// "intention to accelerate", which keeps sticky tyre constraints off (CarPhysics' 1e-5 motorTorque).
    pub fn controls(&mut self, wheels: &[(f32, f32, f32)]) {
        assert_eq!(wheels.len(), self.n, "one control per wheel");
        let col = |f: fn(&(f32, f32, f32)) -> f32| wheels.iter().map(f).collect::<Vec<f32>>();
        let (d, b, s) = (col(|w| w.0), col(|w| w.1), col(|w| w.2));
        unsafe { rsfpx_vehicle_controls(self.raw, d.as_ptr(), b.as_ptr(), s.as_ptr()) }
    }

    /// The first block's wheel state (speeds, angles, timers, jounces; ≤ 24 words, stock PxVehicleWheels4DynData order).
    pub fn seed_dyn(&mut self, words: &[u32]) {
        unsafe { rsfpx_vehicle_seed_dyn(self.raw, words.as_ptr(), words.len() as u32) }
    }
}

impl Drop for Vehicle {
    fn drop(&mut self) {
        unsafe { rsfpx_vehicle_free(self.raw) }
    }
}

#[cfg(test)]
mod tests {
    use super::Wheel;
    use crate::{Body, SceneCfg, Shape, World};

    #[test]
    fn reset_sprung_masses_moves_the_wheels_and_keeps_their_travel_and_state() {
        let _one = crate::one_world();
        let mut w = World::new(&SceneCfg::default()).expect("scene");
        let body = Body { mass: 100.0, inertia: [50.0; 3], body_flags: 0, ..Body::kinematic() };
        let id = w.add_dynamic([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 1.0, 0.5, 2.0)], &body).expect("body");
        let wheels = |y: f32, sprung_mass: f32| {
            [[-1.0, y, 1.5], [1.0, y, 1.5], [-1.0, y, -1.5], [1.0, y, -1.5]].map(|centre| Wheel {
                radius: 0.5, width: 0.1, mass: 25.0, moi: 3.0, damping: 0.25, spring: 20500.0, damper: 2500.0, max_compression: 0.25, max_droop: 0.125,
                sprung_mass, centre, susp_dir: [0.0, -1.0, 0.0], susp_app: centre, tire_app: centre, layer_mask: 1,
            })
        };
        let mut v = w.vehicle(id, &wheels(-0.5, 25.0), 0, 0).expect("vehicle");
        let state: Vec<u32> = (1..=24u8).map(|i| f32::from(i).to_bits()).collect();
        v.seed_dyn(&state);
        let before = w.vehicle_raycast(&mut v);
        // the ray starts max_compression + radius above the centre: a new travel would move it further
        v.reset_sprung_masses(&wheels(-0.25, 30.0).map(|x| Wheel { max_compression: 0.5, max_droop: 0.25, radius: 0.75, ..x }));
        let after = w.vehicle_raycast(&mut v);
        assert_eq!(v.dyn_words()[..24], state);
        for (a, b) in before.iter().zip(&after) {
            assert_eq!([b.start[0] - a.start[0], b.start[1] - a.start[1], b.start[2] - a.start[2]], [0.0, 0.25, 0.0]);
        }
    }

    /// A car's mass round in vanilla (body2World before and after, the stored centre-of-mass frame).
    #[test]
    fn a_stored_mass_frame_is_not_normalized_again() {
        let _one = crate::one_world();
        let f = |w: [u32; 7]| w.map(f32::from_bits);
        let before = f([0xbd8f_fb63, 0xbf72_d02d, 0xbbf3_6a79, 0x3e9e_1de2, 0x432e_1a91, 0x419f_64ef, 0x4106_333b]);
        let after = f([0xbd8f_fb62, 0xbf72_d02c, 0xbbf3_6a78, 0x3e9e_1de0, 0x432e_1a91, 0x419f_64ef, 0x4106_333b]);
        let cmass = f([0x3d81_d9e0, 0xb723_df87, 0xb83f_dc12, 0x3f7f_7c23, 0x3566_dcdd, 0x3f06_af18, 0x3d26_f4a2]);
        let mut w = World::new(&SceneCfg::default()).expect("scene");
        let body = Body { mass: 100.0, inertia: [50.0; 3], body_flags: 0, ..Body::kinematic() };
        let id = w.add_dynamic([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0], &[Shape::new(Shape::BOX, 1.0, 0.5, 2.0)], &body).expect("body");
        w.set_body2world(id, before, Some(cmass));
        w.store_mass_frame(id, 0.01, [0.02; 3], cmass);
        assert_eq!(w.body_core(id)[..14], [after, cmass].concat());
    }
}
