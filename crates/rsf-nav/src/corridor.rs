//! `RustNavmesh`'s corridor wrappers: a native `dtPathCorridor` per agent and the movement-query
//! scratch the batched path following uses (`RecastWrapper.Corridor*`).

use crate::NavMesh;
use crate::ffi::{CorridorApi, Ptr, V3};

/// `RecastWrapper.CreateCorridor`'s corridor, freed on drop.
pub struct Corridor {
    api: CorridorApi,
    ptr: Ptr,
}

/// `RecastWrapper.CreateMovementQuery`'s scratch (one per job thread in vanilla).
pub struct MovementQuery {
    api: CorridorApi,
    ptr: Ptr,
}

fn ok(b: u8) -> bool {
    b != 0
}

impl NavMesh {
    pub fn create_corridor(&self) -> Corridor {
        let api = self.native.api.corridor;
        // SAFETY: no arguments; returns an owned corridor.
        Corridor { api, ptr: unsafe { (api.create)() } }
    }

    pub fn create_movement_query(&self) -> MovementQuery {
        let api = self.native.api.corridor;
        // SAFETY: as create_corridor.
        MovementQuery { api, ptr: unsafe { (api.create_query)() } }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.CorridorMove
    pub fn corridor_move(&self, c: &mut Corridor, desired: [f32; 3], npc_doors: bool) -> Option<([f32; 3], u64)> {
        let d = V3::from(desired);
        let (mut out, mut first) = (V3::default(), 0u64);
        // SAFETY: handles live; pointers to locals.
        let r = unsafe { (c.api.move_to)(*self.handle(), c.ptr, &d, &mut out, &mut first, npc_doors.into()) };
        ok(r).then(|| (out.into(), first))
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.CorridorOptimizeAndMove
    pub fn corridor_optimize_and_move(&self, c: &mut Corridor, next: [f32; 3], range: f32, desired: [f32; 3], npc_doors: bool) -> Option<[f32; 3]> {
        let (n, d) = (V3::from(next), V3::from(desired));
        let (mut out, mut first) = (V3::default(), 0u64);
        // SAFETY: as corridor_move.
        let r = unsafe { (c.api.optimize_and_move)(*self.handle(), c.ptr, &n, range, &d, &mut out, &mut first, npc_doors.into()) };
        ok(r).then(|| out.into())
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.CorridorMoveTargetPosition
    pub fn corridor_move_target(&self, c: &mut Corridor, target: [f32; 3], npc_doors: bool) -> Option<[f32; 3]> {
        let t = V3::from(target);
        let mut out = V3::default();
        // SAFETY: as corridor_move.
        let r = unsafe { (c.api.move_target)(*self.handle(), c.ptr, &t, &mut out, npc_doors.into()) };
        ok(r).then(|| out.into())
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.CorridorFindCorners
    /// (corners, end reached), at most 256 (`CornerBuffer`).
    pub fn corridor_find_corners(&self, c: &mut Corridor, max: usize) -> (Vec<[f32; 3]>, bool) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.Nav.RustNavmesh.CorridorFindCorners");
        let max = max.min(256);
        let mut buf = vec![V3::default(); max];
        // SAFETY: handles live, of the library find_corners came from.
        let (n, end) = unsafe { crate::recast::corridor_find_corners(c.api.find_corners, *self.handle(), c.ptr, &mut buf, max as i32) };
        buf.truncate((n.max(0) as usize).min(max));
        (buf.into_iter().map(Into::into).collect(), end)
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.CorridorIsValid(IntPtr,int,bool,uint,out uint)
    /// (valid, the poly-flag stamp now).
    pub fn corridor_is_valid(&self, c: &mut Corridor, max_look_ahead: i32, npc_doors: bool, stamp: u32) -> (bool, u32) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.Nav.RustNavmesh.CorridorIsValid");
        let mut now = 0u32;
        // SAFETY: as corridor_move.
        let r = unsafe { (c.api.is_valid)(*self.handle(), c.ptr, max_look_ahead, npc_doors.into(), stamp, &mut now) };
        (ok(r), now)
    }

    /// `RecastWrapper.CorridorMoveWithQuery` (the batched path following's step); 0 = not moved.
    #[allow(clippy::too_many_arguments)]
    pub fn corridor_move_with_query(
        &self,
        c: &mut Corridor,
        q: &mut MovementQuery,
        desired: [f32; 3],
        optimize: Option<[f32; 3]>,
        range: f32,
        pos: &mut [f32; 3],
        npc_doors: bool,
    ) -> i32 {
        let d = V3::from(desired);
        let o = optimize.map(V3::from);
        let mut p = V3::from(*pos);
        let op = o.as_ref().map_or(std::ptr::null(), |o| o as *const V3);
        // SAFETY: handles live; `p` is read (the start) and written (the result).
        let moved = unsafe { (c.api.move_with_query)(*self.handle(), c.ptr, q.ptr, &d, op, range, &mut p, npc_doors.into()) };
        if moved != 0 {
            *pos = p.into();
        }
        moved
    }
}

impl Corridor {
    /// `RecastWrapper.CorridorReset`.
    pub fn reset(&mut self, poly: u64, pos: [f32; 3]) {
        let p = V3::from(pos);
        // SAFETY: corridor live.
        unsafe { (self.api.reset)(self.ptr, poly, &p) }
    }

    /// `RecastWrapper.CorridorSetPath`.
    pub fn set_path(&mut self, polys: &[u64], target: [f32; 3]) -> bool {
        let t = V3::from(target);
        // SAFETY: polys.len() refs readable.
        ok(unsafe { (self.api.set_path)(self.ptr, polys.as_ptr(), polys.len() as i32, &t) })
    }

    /// `RecastWrapper.CorridorGetFirstPoly`.
    pub fn first_poly(&self) -> u64 {
        // SAFETY: corridor live.
        unsafe { (self.api.first_poly)(self.ptr) }
    }
}

impl Drop for Corridor {
    fn drop(&mut self) {
        // SAFETY: freed once.
        unsafe { (self.api.free)(self.ptr) }
    }
}

impl Drop for MovementQuery {
    fn drop(&mut self) {
        // SAFETY: freed once.
        unsafe { (self.api.free_query)(self.ptr) }
    }
}

// SAFETY: each owns its native object outright; nothing else points at it.
unsafe impl Send for Corridor {}
// SAFETY: as Corridor.
unsafe impl Send for MovementQuery {}
