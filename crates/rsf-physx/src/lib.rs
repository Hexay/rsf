//! Spike: PhysX 4.1.2 (Unity 6000.3's PhysX) compiled from source behind a flat C shim
//! (`cpp/shim.cpp`). See research/physx-spike.md.

pub mod check;
pub mod oracle;
pub mod replay;
pub mod statics;

use std::ffi::c_void;

/// PxSceneFlag bits used here.
pub mod scene_flag {
    pub const ENABLE_CCD: u32 = 1 << 1;
    pub const DISABLE_CCD_RESWEEP: u32 = 1 << 2;
    pub const ADAPTIVE_FORCE: u32 = 1 << 3;
    pub const ENABLE_AVERAGE_POINT: u32 = 1 << 11;
    pub const ENABLE_PCM: u32 = 1 << 6;
    pub const ENABLE_STABILIZATION: u32 = 1 << 10;
    pub const ENABLE_ENHANCED_DETERMINISM: u32 = 1 << 14;
    pub const ENABLE_FRICTION_EVERY_ITERATION: u32 = 1 << 15;
}

/// PxRigidBodyFlag bits used here.
pub mod body_flag {
    pub const KINEMATIC: u32 = 1 << 0;
    pub const ENABLE_CCD: u32 = 1 << 2;
    pub const ENABLE_CCD_FRICTION: u32 = 1 << 3;
    pub const ENABLE_SPECULATIVE_CCD: u32 = 1 << 5;
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SceneCfg {
    pub gravity: [f32; 3],
    pub bounce_threshold: f32,
    pub friction_offset_threshold: f32,
    pub friction_correlation_distance: f32,
    pub wake_counter_reset: f32,
    pub scene_flags: u32,
    pub friction_type: u32,
    pub solver_type: u32,
    pub broadphase: u32,
    pub ccd_max_passes: u32,
    pub threads: u32,
    /// PxSceneDesc::ccdThreshold: caps the per-pair fast-moving threshold below which CCD skips a sweep.
    pub ccd_threshold: f32,
    /// Unity's layer collision matrix (`Shape::layer` pairs; all ones = everything collides).
    pub collides: [u32; 32],
}

impl Default for SceneCfg {
    /// PxSceneDesc's defaults with Unity's gravity.
    fn default() -> Self {
        SceneCfg {
            gravity: [0.0, -9.81, 0.0],
            bounce_threshold: 0.2 * 10.0,
            friction_offset_threshold: 0.04,
            friction_correlation_distance: 0.025,
            wake_counter_reset: 20.0 * 0.02,
            scene_flags: 0,
            friction_type: 0,
            solver_type: 0,
            broadphase: 0,
            ccd_max_passes: 1,
            threads: 0,
            ccd_threshold: f32::MAX,
            collides: [u32::MAX; 32],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub kind: u32,
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub pose: [f32; 7],
    pub scale: [f32; 3],
    pub static_friction: f32,
    pub dynamic_friction: f32,
    pub restitution: f32,
    pub friction_combine: u32,
    pub restitution_combine: u32,
    pub contact_offset: f32,
    pub rest_offset: f32,
    pub verts: *const f32,
    pub nverts: u32,
    pub tris: *const u32,
    pub ntris: u32,
    pub cook_flags: u32,
    pub layer: u32,
}

impl Shape {
    pub const BOX: u32 = 0;
    pub const SPHERE: u32 = 1;
    pub const CAPSULE: u32 = 2;
    pub const CONVEX: u32 = 3;
    pub const TRIMESH: u32 = 4;
    /// a heightScale, b rowScale, c columnScale; `nverts` rows × `ntris` columns of
    /// PxHeightFieldSample (i16 height, u8 material0 | tess bit 7, u8 material1) packed in `tris`.
    pub const HEIGHTFIELD: u32 = 5;

    pub fn new(kind: u32, a: f32, b: f32, c: f32) -> Self {
        Shape {
            kind,
            a,
            b,
            c,
            pose: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            static_friction: 0.6,
            dynamic_friction: 0.6,
            restitution: 0.0,
            friction_combine: 0,
            restitution_combine: 0,
            contact_offset: 0.01,
            rest_offset: 0.0,
            verts: std::ptr::null(),
            nverts: 0,
            tris: std::ptr::null(),
            ntris: 0,
            cook_flags: 0,
            layer: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub mass: f32,
    pub inertia: [f32; 3],
    pub com_pose: [f32; 7],
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub sleep_threshold: f32,
    pub stabilization_threshold: f32,
    pub max_angular_velocity: f32,
    pub max_depenetration_velocity: f32,
    pub pos_iters: u32,
    pub vel_iters: u32,
    pub body_flags: u32,
    pub lin_vel: [f32; 3],
    pub ang_vel: [f32; 3],
    pub wake_counter: f32,
    /// 1: PxRigidBodyExt::setMassAndUpdateInertia(mass) from the shapes; inertia/com_pose ignored.
    pub compute_mass: u32,
}

impl Body {
    /// A kinematic actor's body: only the flag matters (the shim skips mass and velocities).
    pub fn kinematic() -> Body {
        Body {
            mass: 1.0,
            inertia: [1.0; 3],
            com_pose: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            linear_damping: 0.0,
            angular_damping: 0.05,
            sleep_threshold: 0.01,
            stabilization_threshold: 0.01,
            max_angular_velocity: 7.0,
            max_depenetration_velocity: 10.0,
            pos_iters: 3,
            vel_iters: 1,
            body_flags: body_flag::KINEMATIC,
            lin_vel: [0.0; 3],
            ang_vel: [0.0; 3],
            wake_counter: -1.0,
            compute_mass: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MassFrame {
    pub mass: f32,
    pub inertia: [f32; 3],
    pub com_pose: [f32; 7],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub p: [f32; 3],
    pub q: [f32; 4],
    pub v: [f32; 3],
    pub w: [f32; 3],
    pub sleeping: u32,
}

unsafe extern "C" {
    fn rsfpx_new(cfg: *const SceneCfg) -> *mut c_void;
    fn rsfpx_free(w: *mut c_void);
    fn rsfpx_add_static(w: *mut c_void, pose: *const f32, shapes: *const Shape, n: u32) -> i32;
    fn rsfpx_add_dynamic(w: *mut c_void, pose: *const f32, shapes: *const Shape, n: u32, b: *const Body) -> i32;
    fn rsfpx_step(w: *mut c_void, dt: f32);
    fn rsfpx_state(w: *mut c_void, id: u32, out: *mut State);
    fn rsfpx_mass(w: *mut c_void, id: u32, out: *mut MassFrame);
    fn rsfpx_inertia_candidates(w: *mut c_void, id: u32, mass: f32, out: *mut f32);
}

/// One PxPhysics + PxScene. Not Send: PhysX objects stay on the creating thread here.
pub struct World(*mut c_void);

impl World {
    pub fn new(cfg: &SceneCfg) -> Option<World> {
        let w = unsafe { rsfpx_new(cfg) };
        (!w.is_null()).then_some(World(w))
    }

    /// Shape pointers (verts/tris) must stay valid for the call only: PhysX cooks a copy.
    pub fn add_static(&mut self, pose: [f32; 7], shapes: &[Shape]) -> Result<(), String> {
        let r = unsafe { rsfpx_add_static(self.0, pose.as_ptr(), shapes.as_ptr(), shapes.len() as u32) };
        if r < 0 { Err("static shape failed".into()) } else { Ok(()) }
    }

    pub fn add_dynamic(&mut self, pose: [f32; 7], shapes: &[Shape], body: &Body) -> Result<u32, String> {
        let r = unsafe { rsfpx_add_dynamic(self.0, pose.as_ptr(), shapes.as_ptr(), shapes.len() as u32, body) };
        if r < 0 { Err("dynamic shape failed".into()) } else { Ok(r as u32) }
    }

    pub fn step(&mut self, dt: f32) {
        unsafe { rsfpx_step(self.0, dt) }
    }

    pub fn state(&self, id: u32) -> State {
        let mut s = State::default();
        unsafe { rsfpx_state(self.0, id, &mut s) };
        s
    }

    pub fn mass_frame(&self, id: u32) -> MassFrame {
        let mut m = MassFrame::default();
        unsafe { rsfpx_mass(self.0, id, &mut m) };
        m
    }

    /// Box bodies only: the diagonal inertia for `mass` under the shim's five step orderings.
    pub fn inertia_candidates(&self, id: u32, mass: f32) -> [[f32; 3]; 5] {
        let mut out = [[0.0f32; 3]; 5];
        unsafe { rsfpx_inertia_candidates(self.0, id, mass, out.as_mut_ptr().cast()) };
        out
    }
}

impl Drop for World {
    fn drop(&mut self) {
        unsafe { rsfpx_free(self.0) }
    }
}
