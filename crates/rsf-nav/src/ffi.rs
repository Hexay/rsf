//! `RecastWrapper`'s P/Invokes into `libRustNative.so`, resolved once. Vectors are Unity's
//! `Vector3` (3 × f32, C layout); `bool`s come back as one byte (`MarshalAs U1`).

use std::ffi::{c_char, c_void};

use libloading::Library;

pub type Ptr = *mut c_void;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl From<[f32; 3]> for V3 {
    fn from(a: [f32; 3]) -> Self {
        Self { x: a[0], y: a[1], z: a[2] }
    }
}

impl From<V3> for [f32; 3] {
    fn from(v: V3) -> Self {
        [v.x, v.y, v.z]
    }
}

pub type LoadNavMesh = unsafe extern "C" fn(*const c_char, *mut Ptr, *mut i32, i32) -> Ptr;
pub type DestroyNavMesh = unsafe extern "C" fn(Ptr);
pub type SamplePosition = unsafe extern "C" fn(Ptr, *const V3, *const V3, *mut V3, *mut u64, i32, i32) -> u8;
pub type Raycast = unsafe extern "C" fn(Ptr, *mut u64, *const V3, *const V3, *mut V3, *mut V3, i32) -> u8;
pub type FindPath =
    unsafe extern "C" fn(Ptr, *mut u64, *const V3, *const V3, *mut V3, *mut i32, *mut u64, *mut i32, i32, i32) -> u32;
pub type FindDonut = unsafe extern "C" fn(Ptr, *mut u64, *const V3, f32, f32, f32, i32, *mut V3, *mut i32, i32) -> u8;
pub type IsValidPolyRef = unsafe extern "C" fn(Ptr, u64) -> u8;
pub type AddTile = unsafe extern "C" fn(Ptr, i32, i32, Ptr, i32) -> u8;
pub type RemoveTile = unsafe extern "C" fn(Ptr, i32, i32) -> u8;
pub type SetFlagsForRefs = unsafe extern "C" fn(Ptr, *const u64, i32, u16, u16) -> i32;
pub type SetFlagsInObb = unsafe extern "C" fn(
    Ptr,
    *const V3,
    *const V3,
    f32,
    f32,
    i32,
    u16,
    u16,
    *const V3,
    *const V3,
    i32,
    *mut u64,
    i32,
    *mut i32,
) -> i32;
/// Detour's `dtAlloc(size, DT_ALLOC_PERM)`: tile data native frees itself.
pub type DtAlloc = unsafe extern "C" fn(usize, i32) -> Ptr;

pub struct Api {
    _lib: Library,
    pub load: LoadNavMesh,
    pub destroy: DestroyNavMesh,
    pub sample: SamplePosition,
    pub raycast: Raycast,
    pub find_path: FindPath,
    pub donut: FindDonut,
    pub valid_poly: IsValidPolyRef,
    pub add_tile: AddTile,
    pub remove_tile: RemoveTile,
    pub flags_for_refs: SetFlagsForRefs,
    pub flags_in_obb: SetFlagsInObb,
    pub dt_alloc: DtAlloc,
}

impl Api {
    /// Opens `<install>/RustDedicated_Data/Plugins/libRustNative.so`.
    pub fn open(lib: &std::path::Path) -> Result<Self, String> {
        // SAFETY: vanilla's own library; its initializers only set up its allocator and logging.
        let l = unsafe { Library::new(lib) }.map_err(|e| format!("{}: {e}", lib.display()))?;
        macro_rules! sym {
            ($t:ty, $n:literal) => {{
                // SAFETY: the type is RecastWrapper.cs's declaration of that export.
                let s = unsafe { l.get::<$t>($n) }.map_err(|e| format!("{}: {e}", stringify!($n)))?;
                *s
            }};
        }
        Ok(Self {
            load: sym!(LoadNavMesh, b"LoadNavMesh\0"),
            destroy: sym!(DestroyNavMesh, b"DestroyNavMesh\0"),
            sample: sym!(SamplePosition, b"SamplePosition\0"),
            raycast: sym!(Raycast, b"Raycast\0"),
            find_path: sym!(FindPath, b"FindPath\0"),
            donut: sym!(FindDonut, b"FindDonutPointsInCircle\0"),
            valid_poly: sym!(IsValidPolyRef, b"IsValidPolyRef\0"),
            add_tile: sym!(AddTile, b"AddPrebuiltTileToNavMesh\0"),
            remove_tile: sym!(RemoveTile, b"RemoveTileFromNavMesh\0"),
            flags_for_refs: sym!(SetFlagsForRefs, b"SetPolyFlagsForRefs\0"),
            flags_in_obb: sym!(SetFlagsInObb, b"SetPolyFlagsInObb\0"),
            dt_alloc: sym!(DtAlloc, b"_Z7dtAllocm11dtAllocHint\0"),
            _lib: l,
        })
    }
}
