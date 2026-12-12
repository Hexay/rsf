//! Vanilla's Gen2 navmesh (`Rust.Ai.Gen2.Nav.RustNavmesh`) for the server's AI: the queries go to
//! Facepunch's own Recast/Detour fork, `libRustNative.so`, loaded from the player's install (never
//! shipped), over vanilla's saved `<save>.navmesh`; this crate ports `RustNavmesh`'s managed
//! wrappers around them (`SamplePositionPoly`, `Raycast`, `CalculatePath`, `FindDonutPointsInCircle`).
//! Same binary, same file, same inputs → vanilla's results (docs/server/AI.md § Navmesh).

pub mod build;
pub mod corridor;
pub mod default_nav;
pub mod dict;
pub mod edit;
pub mod independant;
pub mod managed;
pub mod navigation;
pub mod recast;
pub mod replay;
pub mod ffi;
pub mod save;
pub mod save_stats;

use std::ffi::CString;
use std::path::Path;

use ffi::{Api, Ptr, V3};

/// `DtStatus`.
pub const DT_FAILURE: u32 = 0x8000_0000;
pub const DT_BUFFER_TOO_SMALL: u32 = 0x10;
pub const DT_PARTIAL: u32 = 0x40;
/// `RecastWrapper.MAX_PATH_SIZE` (the managed buffers' length).
pub const MAX_PATH: usize = 256;
/// `RustNavmesh.PathfindingMaxIterations`.
pub const PATH_MAX_ITERATIONS: i32 = 1000;
/// `RustNavmesh.FindDonutPointsInCircle`'s cap.
pub const MAX_DONUT: usize = 64;

pub struct NavMesh {
    api: Api,
    handle: Ptr,
    /// `TileChangeVersion`: bumped by every tile landing and poly-flag write (agents re-check
    /// their corridors on a change).
    pub change_version: i32,
    /// `TileDataVersion`: bumped when a tile's data changed (agents re-check their anchor).
    pub data_version: i32,
    /// The file's `ManagedNavPayload` (bounds, build params, tile grid).
    pub payload: Option<build::params::Payload>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Path3 {
    pub corners: Vec<[f32; 3]>,
    pub polys: Vec<u64>,
    /// `NavMeshPathStatus.PathPartial` (else complete).
    pub partial: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    pub hit: bool,
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

impl NavMesh {
    /// `RecastWrapper.LoadNavMesh` on a saved navmesh; the managed blob's head is the payload (its
    /// pending-tile list is unread).
    pub fn load(lib: &Path, navmesh: &Path, threads: i32) -> Result<Self, String> {
        let api = Api::open(lib)?;
        let p = CString::new(navmesh.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        let (mut blob, mut blob_len) = (std::ptr::null_mut(), 0);
        // SAFETY: valid C string and out pointers; returns null on failure.
        let handle = unsafe { (api.load)(p.as_ptr(), &mut blob, &mut blob_len, threads) };
        if handle.is_null() {
            return Err(format!("LoadNavMesh failed: {}", navmesh.display()));
        }
        let payload = (!blob.is_null() && blob_len as usize >= build::params::PAYLOAD_LEN).then(|| {
            // SAFETY: native hands blob_len readable bytes, freed by FreeManagedBlob.
            let b = unsafe { std::slice::from_raw_parts(blob.cast::<u8>(), build::params::PAYLOAD_LEN) };
            build::params::Payload::parse(b)
        });
        if !blob.is_null() {
            // SAFETY: the blob LoadNavMesh returned, freed once.
            unsafe { (api.build.free_blob)(blob) };
        }
        Ok(Self { api, handle, change_version: 0, data_version: 0, payload: payload.flatten() })
    }

    /// `RustNavmesh`'s constructor on an unsaved navmesh (`IndependantNavmesh`): an empty
    /// `CreateEmptyNavMesh` over `payload.bounds` with its lo-res params; tiles land by `add_tile`.
    pub fn empty(lib: &Path, payload: build::params::Payload) -> Result<Self, String> {
        let api = Api::open(lib)?;
        let (lo, hi) = (V3::from(payload.bounds.min()), V3::from(payload.bounds.max()));
        // SAFETY: repr(C) params and bounds by reference, as RecastWrapper's `in` arguments.
        let handle = unsafe { (api.build.create_empty)(&payload.params, &lo, &hi) };
        if handle.is_null() {
            return Err("CreateEmptyNavMesh failed".into());
        }
        Ok(Self { api, handle, change_version: 0, data_version: 0, payload: Some(payload) })
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.SamplePositionPoly
    /// Nearest navmesh point within `extents` (and its poly), `None` when none or at the origin.
    pub fn sample_position(&self, pos: [f32; 3], extents: [f32; 3], gated_doors: bool, npc_doors: bool) -> Option<([f32; 3], u64)> {
        let (p, e) = (V3::from(pos), V3::from(extents));
        let (mut out, mut poly) = (V3::default(), 0u64);
        // SAFETY: handle from LoadNavMesh; all pointers to locals.
        let ok = unsafe { (self.api.sample)(self.handle, &p, &e, &mut out, &mut poly, gated_doors.into(), npc_doors.into()) };
        // `nearestPosition == Vector3.zero` is Unity's approximate equality
        let at_origin = out.x * out.x + out.y * out.y + out.z * out.z < 9.999_999_4e-11;
        (ok != 0 && !at_origin).then_some((out.into(), poly))
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.SamplePosition
    pub fn sample(&self, pos: [f32; 3], extents: [f32; 3], npc_doors: bool) -> Option<[f32; 3]> {
        self.sample_position(pos, extents, false, npc_doors).map(|(p, _)| p)
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.Raycast(ulong,NavVector3,NavVector3,NavHit,bool)
    pub fn raycast(&self, start_ref: &mut u64, start: [f32; 3], end: [f32; 3], npc_doors: bool) -> RayHit {
        let (s, e) = (V3::from(start), V3::from(end));
        let (mut at, mut n) = (V3::default(), V3::default());
        // SAFETY: as sample_position.
        let hit = unsafe { (self.api.raycast)(self.handle, start_ref, &s, &e, &mut at, &mut n, npc_doors.into()) };
        RayHit { hit: hit != 0, position: at.into(), normal: n.into() }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.CalculatePath(ulong,NavVector3,NavVector3,RustNavMeshPath,bool)
    pub fn calculate_path(&self, start_ref: &mut u64, start: [f32; 3], end: [f32; 3], npc_doors: bool) -> Option<Path3> {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.Nav.RustNavmesh.CalculatePath");
        let (s, e) = (V3::from(start), V3::from(end));
        let mut corners = vec![V3::default(); MAX_PATH];
        let mut polys = vec![0u64; MAX_PATH];
        // SAFETY: handle from LoadNavMesh, of the library find_path came from.
        let r = unsafe {
            recast::find_path(self.api.find_path, self.handle, start_ref, &s, &e, &mut corners, &mut polys, PATH_MAX_ITERATIONS, npc_doors.into())
        };
        let Ok((st, n, np)) = r else { return None };
        if st & DT_FAILURE != 0 || n <= 0 {
            return None;
        }
        corners.truncate((n as usize).min(MAX_PATH));
        polys.truncate((np.max(0) as usize).min(MAX_PATH));
        Some(Path3 {
            corners: corners.into_iter().map(Into::into).collect(),
            polys,
            partial: st & (DT_BUFFER_TOO_SMALL | DT_PARTIAL) != 0,
        })
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.FindDonutPointsInCircle
    #[allow(clippy::too_many_arguments)]
    pub fn donut_points(
        &self,
        start_ref: &mut u64,
        center: [f32; 3],
        max_radius: f32,
        min_radius: f32,
        angle_offset: f32,
        count: usize,
        npc_doors: bool,
    ) -> Vec<[f32; 3]> {
        let count = count.min(MAX_DONUT);
        let c = V3::from(center);
        let mut pts = vec![V3::default(); MAX_DONUT];
        let mut found = 0i32;
        // SAFETY: the buffer holds `count` ≤ 64 points.
        let ok = unsafe {
            (self.api.donut)(
                self.handle,
                start_ref,
                &c,
                max_radius,
                min_radius,
                angle_offset,
                count as i32,
                pts.as_mut_ptr(),
                &mut found,
                npc_doors.into(),
            )
        };
        if ok == 0 {
            return Vec::new();
        }
        pts.into_iter().take((found.max(0) as usize).min(count)).map(Into::into).collect()
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.IsValid
    pub fn is_valid(&self) -> bool {
        !self.handle.is_null()
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.IsValidPolyRef
    pub fn is_valid_poly_ref(&self, log: &impl navigation::NavLog, use_unity_navmesh: bool, poly: u64) -> bool {
        if !independant::ensure_new_navmesh(log, use_unity_navmesh) || !self.is_valid() {
            return false;
        }
        self.is_valid_poly(poly)
    }

    pub fn is_valid_poly(&self, poly: u64) -> bool {
        // SAFETY: handle from LoadNavMesh.
        unsafe { (self.api.valid_poly)(self.handle, poly) != 0 }
    }
}

impl Drop for NavMesh {
    fn drop(&mut self) {
        // SAFETY: the handle LoadNavMesh returned, destroyed once.
        unsafe { (self.api.destroy)(self.handle) }
    }
}

// SAFETY: the native navmesh is only read by queries; vanilla calls them from its main thread and
// its tile-builder threads alike.
unsafe impl Send for NavMesh {}
