//! Spheres, capsules and boxes against one cooked hull (`cpp/convex_query.cpp`), answered by UnityPlayer.so or by PhysX
//! from source.

use std::ffi::{CString, c_void};
use std::path::Path;
use std::ptr::null;

use rsf_physics::math::physx::quat_normalized_seq;
use rsf_physics::mesh::convex_query::Moved;
use rsf_physics::{Quat, Vec3, v3};

use crate::World;
use crate::convex::{ConvexCfg, Info, rsfpx_convex_cook, rsfpx_convex_load};

unsafe extern "C" {
    fn rsfpx_unity_calls(so: *const i8) -> *const c_void;
    fn rsfpx_convex_sweep(calls: *const c_void, mesh: *mut c_void, scale: *const f32, pose: *const f32, is_box: i32, moved: *const f32, size: *const f32, dir: *const f32, max: f32, out: *mut f32) -> i32;
    fn rsfpx_convex_overlap(calls: *const c_void, mesh: *mut c_void, scale: *const f32, pose: *const f32, is_box: i32, at: *const f32, size: *const f32) -> i32;
    fn rsfpx_convex_stand(w: *mut c_void, mesh: *mut c_void, scale: *const f32, pose: *const f32) -> *mut c_void;
    fn rsfpx_convex_leave(actor: *mut c_void);
    fn rsfpx_convex_scene_overlap(w: *mut c_void, is_box: i32, at: *const f32, size: *const f32) -> i32;
    fn rsfpx_convex_scene_sweep(w: *mut c_void, is_box: i32, moved: *const f32, size: *const f32, dir: *const f32, max: f32, out: *mut f32) -> i32;
    fn rsfpx_convex_closest(mesh: *mut c_void, scale: *const f32, pose: *const f32, point: *const f32, out: *mut f32) -> i32;
}

/// Whose functions answer.
#[derive(Clone, Copy)]
pub struct Calls(*const c_void);

impl Calls {
    pub const SOURCE: Calls = Calls(null());

    /// `so`: an install's UnityPlayer.so, build 26139947.
    pub fn unity(so: &Path) -> Option<Calls> {
        let so = CString::new(so.to_str()?).ok()?;
        let calls = unsafe { rsfpx_unity_calls(so.as_ptr()) };
        (!calls.is_null()).then_some(Calls(calls))
    }
}

fn words(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn pose(p: Vec3, q: Quat) -> [f32; 7] {
    [p.x, p.y, p.z, q.x, q.y, q.z, q.w]
}

/// Whether it is a box, its pose, its size.
fn shape(m: &Moved) -> (i32, [f32; 7], [f32; 3]) {
    match *m {
        Moved::Capsule { center, rotation, half, radius } => (0, pose(center, rotation), [radius, half, 0.0]),
        Moved::Box { center, rotation, half } => (1, pose(center, rotation), words(half)),
    }
}

/// A hull that stays cooked, under a pose and a scale.
pub struct Placed {
    pub mesh: *mut c_void,
    pub position: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl World {
    /// The cooked mesh itself, kept for the process's life: `stream` if it ships cooked, else `points` cooked.
    pub fn keep_convex(&mut self, points: &[[f32; 3]], stream: Option<&[u8]>) -> Option<*mut c_void> {
        let mut info = Info::default();
        let mesh = unsafe {
            match stream {
                Some(s) => rsfpx_convex_load(self.0, s.as_ptr(), s.len() as u32, &mut info),
                None => rsfpx_convex_cook(self.0, points.as_ptr().cast(), points.len() as u32, &ConvexCfg::default(), &mut info),
            }
        };
        (!mesh.is_null()).then_some(mesh)
    }

    /// Puts the hull into the scene; creating the actor normalises its rotation.
    pub fn stand(&self, hull: &Placed) -> Standing<'_> {
        Standing(self, unsafe { rsfpx_convex_stand(self.0, hull.mesh, words(hull.scale).as_ptr(), pose(hull.position, hull.rotation).as_ptr()) })
    }
}

/// A hull in the scene until it is dropped.
pub struct Standing<'w>(&'w World, *mut c_void);

impl Drop for Standing<'_> {
    fn drop(&mut self) {
        unsafe { rsfpx_convex_leave(self.1) };
    }
}

impl Standing<'_> {
    /// `PxScene::overlap` of `m`, PhysX from source.
    pub fn overlaps(&self, m: &Moved) -> bool {
        let (is_box, at, size) = shape(m);
        unsafe { rsfpx_convex_scene_overlap(self.0.0, is_box, at.as_ptr(), size.as_ptr()) != 0 }
    }

    /// `PxScene::sweep` of `m`, PhysX from source: `(distance, point, normal)`.
    pub fn sweep(&self, m: &Moved, dir: Vec3, max: f32) -> Option<(f32, Vec3, Vec3)> {
        let (mut o, (is_box, at, size)) = ([0.0f32; 7], shape(m));
        let hit = unsafe { rsfpx_convex_scene_sweep(self.0.0, is_box, at.as_ptr(), size.as_ptr(), words(dir).as_ptr(), max, o.as_mut_ptr()) };
        (hit != 0).then(|| (o[0], v3(o[1], o[2], o[3]), v3(o[4], o[5], o[6])))
    }
}

impl Placed {
    fn pose(&self) -> [f32; 7] {
        pose(self.position, quat_normalized_seq(self.rotation))
    }

    /// `(distance, point, normal)`; an initial overlap is a hit at distance 0.
    pub fn sweep(&self, by: Calls, m: &Moved, dir: Vec3, max: f32) -> Option<(f32, Vec3, Vec3)> {
        let (mut o, (is_box, at, size)) = ([0.0f32; 7], shape(m));
        let hit = unsafe { rsfpx_convex_sweep(by.0, self.mesh, words(self.scale).as_ptr(), self.pose().as_ptr(), is_box, at.as_ptr(), size.as_ptr(), words(dir).as_ptr(), max, o.as_mut_ptr()) };
        (hit != 0).then(|| (o[0], v3(o[1], o[2], o[3]), v3(o[4], o[5], o[6])))
    }

    pub fn overlaps(&self, by: Calls, m: &Moved) -> bool {
        let (is_box, at, size) = shape(m);
        unsafe { rsfpx_convex_overlap(by.0, self.mesh, words(self.scale).as_ptr(), self.pose().as_ptr(), is_box, at.as_ptr(), size.as_ptr()) != 0 }
    }

    /// PhysX from source: the hull's point closest to `point`, `None` inside it.
    pub fn closest_point(&self, point: Vec3) -> Option<Vec3> {
        let mut o = [0.0f32; 3];
        let out = unsafe { rsfpx_convex_closest(self.mesh, words(self.scale).as_ptr(), self.pose().as_ptr(), words(point).as_ptr(), o.as_mut_ptr()) };
        (out != 0).then(|| v3(o[0], o[1], o[2]))
    }
}
