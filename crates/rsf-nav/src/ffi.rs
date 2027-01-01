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
pub type FindWall = unsafe extern "C" fn(Ptr, *mut u64, *const V3, f32, *mut f32, *mut V3, *mut V3, i32) -> u8;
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
pub type Create = unsafe extern "C" fn() -> Ptr;
pub type Free = unsafe extern "C" fn(Ptr);
pub type MoveWithQuery = unsafe extern "C" fn(Ptr, Ptr, Ptr, *const V3, *const V3, f32, *mut V3, i32) -> i32;
pub type CorridorReset = unsafe extern "C" fn(Ptr, u64, *const V3);
pub type CorridorSetPath = unsafe extern "C" fn(Ptr, *const u64, i32, *const V3) -> u8;
pub type CorridorMove = unsafe extern "C" fn(Ptr, Ptr, *const V3, *mut V3, *mut u64, i32) -> u8;
pub type CorridorMoveTarget = unsafe extern "C" fn(Ptr, Ptr, *const V3, *mut V3, i32) -> u8;
pub type CorridorOptimizeAndMove = unsafe extern "C" fn(Ptr, Ptr, *const V3, f32, *const V3, *mut V3, *mut u64, i32) -> u8;
pub type CorridorFindCorners = unsafe extern "C" fn(Ptr, Ptr, *mut V3, i32, *mut u8) -> i32;
pub type CorridorIsValid = unsafe extern "C" fn(Ptr, Ptr, i32, i32, u32, *mut u32) -> u8;
pub type CorridorFirstPoly = unsafe extern "C" fn(Ptr) -> u64;

/// The `dtPathCorridor` exports (`RustNavMeshAgent`'s path following).
#[derive(Clone, Copy)]
pub struct CorridorApi {
    pub create: Create,
    pub free: Free,
    pub create_query: Create,
    pub free_query: Free,
    pub move_with_query: MoveWithQuery,
    pub reset: CorridorReset,
    pub set_path: CorridorSetPath,
    pub move_to: CorridorMove,
    pub move_target: CorridorMoveTarget,
    pub optimize_and_move: CorridorOptimizeAndMove,
    pub find_corners: CorridorFindCorners,
    pub is_valid: CorridorIsValid,
    pub first_poly: CorridorFirstPoly,
}

pub struct Api {
    _lib: Library,
    pub load: LoadNavMesh,
    pub destroy: DestroyNavMesh,
    pub sample: SamplePosition,
    pub raycast: Raycast,
    pub find_path: FindPath,
    pub donut: FindDonut,
    pub wall: FindWall,
    pub valid_poly: IsValidPolyRef,
    pub add_tile: AddTile,
    pub remove_tile: RemoveTile,
    pub flags_for_refs: SetFlagsForRefs,
    pub flags_in_obb: SetFlagsInObb,
    pub dt_alloc: DtAlloc,
    pub corridor: CorridorApi,
    pub build: crate::build::ffi::BuildApi,
    /// `build::cache::host_sum`; `None` with the tile cache off.
    pub tile_host: Option<[u8; 32]>,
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
            wall: sym!(FindWall, b"FindDistanceToWall\0"),
            valid_poly: sym!(IsValidPolyRef, b"IsValidPolyRef\0"),
            add_tile: sym!(AddTile, b"AddPrebuiltTileToNavMesh\0"),
            remove_tile: sym!(RemoveTile, b"RemoveTileFromNavMesh\0"),
            flags_for_refs: sym!(SetFlagsForRefs, b"SetPolyFlagsForRefs\0"),
            flags_in_obb: sym!(SetFlagsInObb, b"SetPolyFlagsInObb\0"),
            dt_alloc: sym!(DtAlloc, b"_Z7dtAllocm11dtAllocHint\0"),
            corridor: CorridorApi {
                create: sym!(Create, b"CreateCorridor\0"),
                free: sym!(Free, b"FreeCorridor\0"),
                create_query: sym!(Create, b"CreateMovementQuery\0"),
                free_query: sym!(Free, b"FreeMovementQuery\0"),
                move_with_query: sym!(MoveWithQuery, b"CorridorMoveWithQuery\0"),
                reset: sym!(CorridorReset, b"CorridorReset\0"),
                set_path: sym!(CorridorSetPath, b"CorridorSetPath\0"),
                move_to: sym!(CorridorMove, b"CorridorMove\0"),
                move_target: sym!(CorridorMoveTarget, b"CorridorMoveTargetPosition\0"),
                optimize_and_move: sym!(CorridorOptimizeAndMove, b"CorridorOptimizeAndMove\0"),
                find_corners: sym!(CorridorFindCorners, b"CorridorFindCorners\0"),
                is_valid: sym!(CorridorIsValid, b"CorridorIsValid\0"),
                first_poly: sym!(CorridorFirstPoly, b"CorridorGetFirstPoly\0"),
            },
            build: crate::build::ffi::BuildApi::open(&l)?,
            tile_host: crate::build::cache::host_sum(lib),
            _lib: l,
        })
    }
}
