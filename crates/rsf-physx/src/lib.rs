//! Spike: PhysX 4.1.2 (Unity 6000.3's) from source behind a C shim (`cpp/shim.cpp`). See research/physx-spike.md.
mod actor;
pub mod answers;
pub mod batch;
pub mod bv4;
mod ccd;
pub mod check;
pub mod constraint_pool;
pub mod contacts;
pub mod convex;
pub mod convex_query;
pub mod core_probe;
pub mod dropped;
pub mod given_ids;
pub mod hinge;
pub mod tow;
pub mod ids;
pub mod joints;
pub mod local_pose;
mod moves;
pub mod oracle;
pub mod pile;
pub mod query;
pub mod replay;
pub mod reports;
pub mod statics;
mod touches;
pub mod tire;
pub mod vehicle;

use std::ffi::c_void;

/// TODO: drop it; worlds share the process' PhysX since `cpp/process.cpp` and may live side by side.
#[cfg(test)]
pub(crate) fn one_world() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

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
    /// Not PhysX's: with `ENABLE_CCD`, Unity's `Continuous` (swept against statics only; `filter_shader`).
    pub const CCD_STATICS_ONLY: u32 = 1 << 16;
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
    /// What an ignored layer pair becomes: `IGNORED_SUPPRESS` is Unity's (research/physx-spike.md
    /// § Sleep rule); `IGNORED_COUNTED` keeps it as a sleep-counted pair without contacts.
    pub ignored: u32,
}

pub const IGNORED_COUNTED: u32 = 0;
pub const IGNORED_SUPPRESS: u32 = 1;
pub const IGNORED_KILL: u32 = 2;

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
            ignored: IGNORED_SUPPRESS,
        }
    }
}

/// `'a`: the mesh buffers `verts`/`tris` point into (`Shape::mesh`); a dropped owner is a compile error.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Shape<'a> {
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
    verts: *const f32,
    pub nverts: u32,
    tris: *const u32,
    pub ntris: u32,
    pub cook_flags: u32,
    /// Unity layer in the low 5 bits; above them an ignore group (same nonzero group: no contact).
    pub layer: u32,
    /// ≠ 0: shapes with the same key share one cooked mesh (the first one's vertices).
    pub mesh_key: u64,
    /// ≠ 0: no contact with shapes of this ignore group (`Physics.IgnoreCollision` of one body
    /// against a `CreateGibs` call's pieces); filter word1.
    pub ignores: u32,
    /// ≠ 0: a trigger shape (`Collider.isTrigger`): trigger pairs, no contacts.
    pub trigger: u32,
    /// Layers it has no contact with, whatever the matrix says (`Collider.excludeLayers`); filter word3.
    pub excludes: u32,
    mesh: std::marker::PhantomData<&'a [f32]>,
}

impl Shape<'_> {
    pub const BOX: u32 = 0;
    pub const SPHERE: u32 = 1;
    pub const CAPSULE: u32 = 2;
    pub const CONVEX: u32 = 3;
    pub const TRIMESH: u32 = 4;
    /// a heightScale, b rowScale, c columnScale; `nverts` rows × `ntris` columns of
    /// PxHeightFieldSample (i16 height, u8 material0 | tess bit 7, u8 material1) packed in `tris`.
    pub const HEIGHTFIELD: u32 = 5;

    pub fn new(kind: u32, a: f32, b: f32, c: f32) -> Shape<'static> {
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
            mesh_key: 0,
            ignores: 0,
            trigger: 0,
            excludes: 0,
            mesh: std::marker::PhantomData,
        }
    }

    /// This shape over `verts`/`tris` (empty: none); `nverts`/`ntris` must already fit them.
    /// ```compile_fail
    /// let s = { let v = vec![0.0f32; 3]; rsf_physx::Shape::new(rsf_physx::Shape::CONVEX, 0.0, 0.0, 0.0).mesh(&v, &[]) };
    /// ```
    pub fn mesh<'b>(self, verts: &'b [f32], tris: &'b [u32]) -> Shape<'b> {
        let rows = if self.kind == Self::HEIGHTFIELD { self.nverts as usize * self.ntris as usize } else { self.ntris as usize * 3 };
        assert!(self.nverts as usize * 3 <= verts.len() || self.kind == Self::HEIGHTFIELD, "nverts past the buffer");
        assert!(rows <= tris.len(), "ntris past the buffer");
        let verts = if verts.is_empty() { std::ptr::null() } else { verts.as_ptr() };
        let tris = if tris.is_empty() { std::ptr::null() } else { tris.as_ptr() };
        Shape { verts, tris, mesh: std::marker::PhantomData, ..self }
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
    /// 2: the same, then `Rigidbody.centerOfMass = com_pose`'s position: mass and inertia retaken
    /// about it, as Unity's automatic tensor is (SubmarineDuo's inertiaTensor matches bit for bit).
    pub compute_mass: u32,
    /// `RigidbodyConstraints`' frozen rotation axes (1 x, 2 y, 4 z), applied after every mass update
    /// (`cpp/constraints.cpp`).
    pub frozen: u32,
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
            frozen: 0,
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

impl State {
    /// port: Transform.SetPositionAndRotation (UnityPlayer 0xd19d20) — the pose's rotation as the Transform holds it:
    /// divided by its length, each SSE lane adding the squares in its own order.
    pub fn transform_q(&self) -> [f32; 4] {
        let s = self.q.map(|v| v * v);
        let pair = |i: usize| s[(i + 1) % 4] + s[i % 4];
        std::array::from_fn(|i| self.q[i] / (pair(i + 2) + pair(i)).sqrt())
    }
}

unsafe extern "C" {
    fn rsfpx_new(cfg: *const SceneCfg) -> *mut c_void;
    fn rsfpx_free(w: *mut c_void);
    fn rsfpx_add_static(w: *mut c_void, pose: *const f32, shapes: *const Shape<'static>, n: u32) -> i32;
    fn rsfpx_add_dynamic(w: *mut c_void, pose: *const f32, shapes: *const Shape<'static>, n: u32, b: *const Body, sync: *const u8, n_sync: u32) -> i32;
    fn rsfpx_step(w: *mut c_void, dt: f32);
    fn rsfpx_state(w: *mut c_void, id: u32, out: *mut State);
    fn rsfpx_mass(w: *mut c_void, id: u32, out: *mut MassFrame);
    fn rsfpx_inertia_candidates(w: *mut c_void, id: u32, mass: f32, out: *mut f32);
    fn rsfpx_pairs(w: *mut c_void, id: u32, out: *mut u32, cap: u32, n: *mut u32) -> u32;
    fn rsfpx_remove_static(w: *mut c_void, id: u32);
    fn rsfpx_remove_dynamic(w: *mut c_void, id: u32);
    fn rsfpx_move_shape(w: *mut c_void, id: u32, index: u32, pose: *const f32, com: *const f32);
    fn rsfpx_detach_shape(w: *mut c_void, id: u32, index: u32);
    fn rsfpx_switch_shapes(w: *mut c_void, id: u32, index: *const u32, n: u32, on: u32, own_mass: u32, com: *const f32);
    fn rsfpx_shape_count(w: *mut c_void, id: u32) -> u32;
}

/// One broadphase pair of a body: the partner's static number (1-based insertion order; 0 = a
/// dynamic) and PhysX's interaction kind (0 overlap = counted, 1 trigger, 2 suppressed marker).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub partner: u32,
    pub kind: u8,
}

/// One PxScene; its PxPhysics is the process', shared by every live World. Not Send: PhysX objects stay on the creating
/// thread here.
pub struct World(*mut c_void);

impl World {
    pub fn new(cfg: &SceneCfg) -> Option<World> {
        let w = unsafe { rsfpx_new(cfg) };
        (!w.is_null()).then_some(World(w))
    }

    /// Shape pointers (verts/tris) must stay valid for the call only: PhysX cooks a copy. Returns
    /// the static's handle (its pair partner number − 1).
    pub fn add_static(&mut self, pose: [f32; 7], shapes: &[Shape]) -> Result<u32, String> {
        let r = unsafe { rsfpx_add_static(self.0, pose.as_ptr(), shapes.as_ptr().cast(), shapes.len() as u32) };
        if r < 0 { Err("static shape failed".into()) } else { Ok(r as u32) }
    }

    pub fn remove_static(&mut self, id: u32) {
        unsafe { rsfpx_remove_static(self.0, id) }
    }

    pub fn remove_dynamic(&mut self, id: u32) {
        unsafe { rsfpx_remove_dynamic(self.0, id) }
    }

    pub fn add_dynamic(&mut self, pose: [f32; 7], shapes: &[Shape], body: &Body) -> Result<u32, String> {
        self.add_dynamic_synced(pose, shapes, body, &[])
    }

    /// `add_dynamic` with a `compute_mass` body's Unity mass sync: Unity reruns its automatic mass
    /// (`setMassAndUpdateInertia`) as each collider joins and again on each enable, and every rerun is
    /// a `setCMassLocalPose` round trip, `q·c·c⁻¹`, that never renormalises the actor pose: |q|² grows
    /// by |c|⁴ a time (SubmarineDuo: 92 before ServerInit, |q|² 1+1.25e-5). Each `sync` entry is one
    /// rerun, after attaching the next shape when 1; 0 is a trigger joining (no shape here, no mass)
    /// or an enable. Shapes left over attach after; `compute_mass` 2's centre of mass rerun comes last.
    pub fn add_dynamic_synced(&mut self, pose: [f32; 7], shapes: &[Shape], body: &Body, sync: &[u8]) -> Result<u32, String> {
        let r = unsafe { rsfpx_add_dynamic(self.0, pose.as_ptr(), shapes.as_ptr().cast(), shapes.len() as u32, body, sync.as_ptr(), sync.len() as u32) };
        if r < 0 { Err("dynamic shape failed".into()) } else { Ok(r as u32) }
    }

    /// Unity's transform sync of a moved collider: body `id`'s shape `index` (attach order) to `pose` (setLocalPose
    /// normalizes it), then one mass rerun about the explicit centre of mass `com` (`None`: automatic).
    pub fn move_shape(&mut self, id: u32, index: u32, pose: [f32; 7], com: Option<[f32; 3]>) {
        let com = com.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());
        unsafe { rsfpx_move_shape(self.0, id, index, pose.as_ptr(), com) }
    }

    /// A collider of body `id` is disabled: its shape `index` leaves (the last shape takes its place), then one
    /// mass rerun.
    pub fn detach_shape(&mut self, id: u32, index: u32) {
        unsafe { rsfpx_detach_shape(self.0, id, index) }
    }

    /// A script's `SetActive` over a group of body `id`'s colliders: they leave, or join last, each with a mass rerun
    /// about `com` unless the body keeps its `own_mass`. `index` (attach order) counts at the body's first call only.
    pub fn switch_shapes(&mut self, id: u32, index: &[u32], on: bool, com: Option<[f32; 3]>, own_mass: bool) {
        let com = com.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());
        unsafe { rsfpx_switch_shapes(self.0, id, index.as_ptr(), index.len() as u32, u32::from(on), u32::from(own_mass), com) }
    }

    pub fn shape_count(&self, id: u32) -> u32 {
        unsafe { rsfpx_shape_count(self.0, id) }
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

    /// Body `id`'s current pairs and PhysX's counted-interaction number (sleep clusterFactor − 1).
    pub fn pairs(&self, id: u32) -> (u32, Vec<Pair>) {
        let mut buf = [0u32; 256];
        let mut n = 0u32;
        let counted = unsafe { rsfpx_pairs(self.0, id, buf.as_mut_ptr(), buf.len() as u32, &mut n) };
        (counted, buf[..n as usize].iter().map(|&v| Pair { partner: v & 0xff_ffff, kind: (v >> 24) as u8 }).collect())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        unsafe { rsfpx_free(self.0) }
    }
}
