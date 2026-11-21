//! Runtime navmesh changes: `RustNavmesh.AddTile`/`FailTile` (tile rebuilds) and the door gates'
//! poly-flag writes, through the same native calls vanilla makes.

use crate::NavMesh;
use crate::ffi::V3;

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.DoorPolyFlagMasks
/// `DoorPolyState` → (setFlags, clearFlags).
pub fn door_masks(state: i32) -> (u16, u16) {
    match state {
        0 => (1, 32),
        1 => (32, 1),
        _ => (0, 33),
    }
}

/// `SetDoorPolyFlags`' native inputs.
#[derive(Debug, Clone, Default)]
pub struct DoorObb {
    pub center: [f32; 3],
    pub half_extents: [f32; 3],
    pub axis: [f32; 2],
    pub state: i32,
    pub area: i32,
    pub owner: [f32; 3],
    pub owners: Vec<[f32; 3]>,
    pub max_out: usize,
}

impl NavMesh {
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.AddTile
    /// Adds a built tile (Detour tile bytes); on failure the slot is cleared, as `FailTile` does.
    pub fn add_tile(&mut self, tx: i32, ty: i32, data: &[u8]) -> bool {
        let Ok(len) = i32::try_from(data.len()) else { return false };
        // SAFETY: dtAlloc returns len writable bytes or null; on success native owns them.
        let ok = unsafe {
            let p = (self.api.dt_alloc)(data.len(), 0);
            if p.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p.cast::<u8>(), data.len());
            (self.api.add_tile)(self.handle, tx, ty, p, len) != 0
        };
        if !ok {
            self.remove_tile(tx, ty);
            return false;
        }
        self.change_version += 1;
        self.data_version += 1;
        true
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.FailTile
    /// The data version moves only when the slot held a tile (`tile.hasData`).
    pub fn remove_tile(&mut self, tx: i32, ty: i32) -> bool {
        // SAFETY: handle from LoadNavMesh; an empty slot is a no-op failure.
        let had = unsafe { (self.api.remove_tile)(self.handle, tx, ty) != 0 };
        self.change_version += 1;
        self.data_version += i32::from(had);
        had
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.SetDoorPolyFlagsForRefs
    pub fn set_door_flags_for_refs(&mut self, refs: &[u64], state: i32) -> i32 {
        let (set, clear) = door_masks(state);
        // SAFETY: refs.len() readable refs.
        let n = unsafe { (self.api.flags_for_refs)(self.handle, refs.as_ptr(), refs.len() as i32, set, clear) };
        self.change_version += i32::from(n > 0);
        n
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.SetDoorPolyFlags
    /// The polys it changed (native's count, ≤ `max_out` of them listed).
    pub fn set_door_flags(&mut self, d: &DoorObb) -> (i32, Vec<u64>) {
        let (set, clear) = door_masks(d.state);
        let owners: Vec<V3> = d.owners.iter().copied().map(Into::into).collect();
        let mut out = vec![0u64; d.max_out];
        let mut n = 0;
        let (c, h, o) = (V3::from(d.center), V3::from(d.half_extents), V3::from(d.owner));
        // SAFETY: in-params live for the call; out holds max_out refs.
        let r = unsafe {
            (self.api.flags_in_obb)(
                self.handle,
                &c,
                &h,
                d.axis[0],
                d.axis[1],
                d.area,
                set,
                clear,
                &o,
                if owners.is_empty() { std::ptr::null() } else { owners.as_ptr() },
                owners.len() as i32,
                if out.is_empty() { std::ptr::null_mut() } else { out.as_mut_ptr() },
                d.max_out as i32,
                &mut n,
            )
        };
        out.truncate((n.max(0) as usize).min(d.max_out));
        self.change_version += i32::from(r > 0);
        (r, out)
    }
}
