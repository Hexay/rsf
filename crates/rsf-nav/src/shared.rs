//! The native navmesh behind every [`NavMesh`] hold: vanilla has one default navmesh, which its
//! NPCs, animals and livestock all walk.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::NavMesh;
use crate::ffi::{Api, Ptr};

/// The handle, destroyed with its last hold.
struct Handle(Ptr);

// SAFETY: the library keeps no thread-bound state for a navmesh; `Native`'s mutex lets one thread in at a time.
unsafe impl Send for Handle {}

pub struct Native {
    pub api: Api,
    handle: Mutex<Handle>,
    change_version: AtomicI32,
    data_version: AtomicI32,
    unbuilt: AtomicBool,
}

/// The native navmesh, held for one call.
pub struct Locked<'a>(MutexGuard<'a, Handle>);

impl std::ops::Deref for Locked<'_> {
    type Target = Ptr;
    fn deref(&self) -> &Ptr {
        &self.0.0
    }
}

impl Native {
    pub fn new(api: Api, handle: Ptr) -> Arc<Self> {
        let (change_version, data_version) = Default::default();
        Arc::new(Self { api, handle: Mutex::new(Handle(handle)), change_version, data_version, unbuilt: AtomicBool::new(false) })
    }

    fn lock(&self) -> Locked<'_> {
        Locked(self.handle.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        let h = *self.lock();
        // SAFETY: the handle Load/CreateEmptyNavMesh returned, destroyed once.
        unsafe { (self.api.destroy)(h) }
    }
}

impl NavMesh {
    /// Another hold on the same native navmesh: what one changes, all see.
    pub fn share(&self) -> Self {
        Self { native: self.native.clone(), payload: self.payload }
    }

    /// `IsBuilt()`: false from [`Self::set_built`]`(false)` until its builder has landed every tile once. Vanilla's
    /// agents and `RustNavMeshHelpers` use only a built navmesh, so an unbuilt one's queries find nothing.
    pub fn is_built(&self) -> bool {
        !self.native.unbuilt.load(Relaxed)
    }

    pub fn set_built(&self, built: bool) {
        self.native.unbuilt.store(!built, Relaxed);
    }

    pub(crate) fn handle(&self) -> Locked<'_> {
        self.native.lock()
    }

    /// `TileChangeVersion`: bumped by every tile landing and poly-flag write (agents re-check
    /// their corridors on a change).
    pub fn change_version(&self) -> i32 {
        self.native.change_version.load(Relaxed)
    }

    /// `TileDataVersion`: bumped when a tile's data changed (agents re-check their anchor).
    pub fn data_version(&self) -> i32 {
        self.native.data_version.load(Relaxed)
    }

    pub(crate) fn bump(&self, change: bool, data: bool) {
        self.native.change_version.fetch_add(change.into(), Relaxed);
        self.native.data_version.fetch_add(data.into(), Relaxed);
    }
}
