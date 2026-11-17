//! `RecastWrapper`'s tile-build P/Invokes (`BackgroundTileBuilder.DoWorkFromBackgroundThread`).

use libloading::Library;

use super::params::{BuildParams, BuildVolume};
use crate::ffi::{Ptr, V3};

pub type SetLegacyBuild = unsafe extern "C" fn(u8);
pub type ComputeTriangleYExtent = unsafe extern "C" fn(*const V3, *const i32, i32, f32, f32, f32, f32, *mut f32, *mut f32) -> u8;
pub type CreateHeightFieldRaw =
    unsafe extern "C" fn(*const BuildParams, *const V3, i32, *const i32, i32, *const V3, *const V3, *const u8) -> Ptr;
pub type CreateCompactHeightField = unsafe extern "C" fn(*const BuildParams, Ptr, *const BuildVolume, i32) -> Ptr;
pub type CreatePolymesh = unsafe extern "C" fn(*const BuildParams, Ptr) -> Ptr;
pub type CreateDetailPolymesh = unsafe extern "C" fn(*const BuildParams, Ptr, Ptr, f32, f32) -> Ptr;
pub type CreateNavData = unsafe extern "C" fn(*const BuildParams, i32, i32, Ptr, Ptr, *mut i32) -> Ptr;
pub type FreePtr = unsafe extern "C" fn(Ptr) -> u8;
pub type FreeManagedBlob = unsafe extern "C" fn(Ptr);
pub type CreateEmptyNavMesh = unsafe extern "C" fn(*const BuildParams, *const V3, *const V3) -> Ptr;

#[derive(Clone, Copy)]
pub struct BuildApi {
    pub set_legacy: SetLegacyBuild,
    pub y_extent: ComputeTriangleYExtent,
    pub heightfield: CreateHeightFieldRaw,
    pub compact: CreateCompactHeightField,
    pub polymesh: CreatePolymesh,
    pub detail: CreateDetailPolymesh,
    pub nav_data: CreateNavData,
    pub free_heightfield: FreePtr,
    pub free_compact: FreePtr,
    pub free_polymesh: FreePtr,
    pub free_detail: FreePtr,
    pub free_tile: FreePtr,
    pub free_blob: FreeManagedBlob,
    pub create_empty: CreateEmptyNavMesh,
}

impl BuildApi {
    pub fn open(l: &Library) -> Result<Self, String> {
        macro_rules! sym {
            ($t:ty, $n:literal) => {{
                // SAFETY: the type is RecastWrapper.cs's declaration of that export.
                let s = unsafe { l.get::<$t>($n) }.map_err(|e| format!("{}: {e}", stringify!($n)))?;
                *s
            }};
        }
        Ok(Self {
            set_legacy: sym!(SetLegacyBuild, b"SetLegacyBuild\0"),
            y_extent: sym!(ComputeTriangleYExtent, b"ComputeTriangleYExtent\0"),
            heightfield: sym!(CreateHeightFieldRaw, b"CreateHeightFieldRaw\0"),
            compact: sym!(CreateCompactHeightField, b"CreateCompactHeightField\0"),
            polymesh: sym!(CreatePolymesh, b"CreatePolymesh\0"),
            detail: sym!(CreateDetailPolymesh, b"CreateDetailPolymesh\0"),
            nav_data: sym!(CreateNavData, b"CreateNavData\0"),
            free_heightfield: sym!(FreePtr, b"FreeHeightField\0"),
            free_compact: sym!(FreePtr, b"FreeCompactHeightField\0"),
            free_polymesh: sym!(FreePtr, b"FreePolymesh\0"),
            free_detail: sym!(FreePtr, b"FreeDetailPolymesh\0"),
            free_tile: sym!(FreePtr, b"FreeTileData\0"),
            free_blob: sym!(FreeManagedBlob, b"FreeManagedBlob\0"),
            create_empty: sym!(CreateEmptyNavMesh, b"CreateEmptyNavMesh\0"),
        })
    }
}
