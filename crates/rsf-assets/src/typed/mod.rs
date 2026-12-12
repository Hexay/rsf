//! Hand-written decoders for the hot classes, reading straight from an object's bytes into plain
//! structs. Each is guarded by the hash of the type tree it was written against: a different
//! tree is an error, never a silent fallback. The generic [`crate::object::read`] stays the
//! (slow) path for anything else.

mod avatar;
mod clip;
mod common;
mod controller;
mod controller_states;
mod cursor;
mod format;
mod hash;
mod material;
mod mesh;
mod mesh_parts;
mod scene;
mod skinned;
mod texture;
mod vertex;

pub use avatar::{Avatar, Axes, Human, HumanBone, HumanDescription, Skeleton, SkeletonBone};
pub use clip::{AnimationClip, ClipEvent, DenseClip, GenericBinding, MuscleClip};
pub use common::{Aabb, StreamInfo, TextureSettings, Xform};
pub use controller::{AnimatorController, DefaultValues, Layer, ValueConstant};
pub use controller_states::{
    Blend2d, BlendNode, Condition, SelectorState, State, StateMachine, Transition,
};
pub use skinned::{Animator, SkinnedMeshRenderer};
pub use cursor::Cursor;
pub use format::{VertexFormat, half_to_f32};
pub use hash::tree_hash;
pub use material::{Material, TexEnv};
pub use mesh::{IndexFormat, Mesh};
pub use mesh_parts::{
    BlendShapeChannel, BlendShapeVertex, BlendShapes, CompressedMesh, MeshBlendShape, MeshLodInfo,
    MeshLodRange, PackedBitVector, SubMesh,
};
pub use scene::{GameObject, MeshFilter, MeshRenderer, Transform};
pub use texture::{Cubemap, Texture2D, Texture2DArray};
pub use vertex::{Attribute, AttributeView, ChannelInfo, VertexLayout, Vertices};

use crate::serialized::{Object, SerializedFile};
use std::fmt;
use std::io;

/// A class decodable from its raw bytes, written for the trees in `HASHES`.
pub trait Decode<'a>: Sized {
    const CLASS_ID: i32;
    const NAME: &'static str;
    const HASHES: &'static [u64];
    /// Reads every field in tree order; [`read`] checks the object was consumed exactly.
    fn decode(c: &mut Cursor<'a>) -> io::Result<Self>;
}

#[derive(Debug)]
pub enum Error {
    /// The object isn't of the decoder's class.
    WrongClass {
        name: &'static str,
        expected: i32,
        found: i32,
    },
    /// The file's type tree for this class differs from the one the decoder was written for.
    HashMismatch {
        name: &'static str,
        class_id: i32,
        hash: u64,
        expected: &'static [u64],
    },
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::WrongClass {
                name,
                expected,
                found,
            } => write!(f, "{name} decoder (class {expected}) given class {found}"),
            Error::HashMismatch {
                name,
                class_id,
                hash,
                expected,
            } => write!(
                f,
                "{name} (class {class_id}): type tree hash {hash:#018x} is not one this decoder \
                 was written for ({expected:#018x?}); use the generic Value reader"
            ),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// Checks `o`'s class and tree hash against `T`, then decodes it from `data`, the serialized
/// file `sf` was parsed from.
pub fn read<'a, T: Decode<'a>>(
    data: &'a [u8],
    sf: &SerializedFile,
    o: &Object,
) -> Result<T, Error> {
    if o.class_id != T::CLASS_ID {
        return Err(Error::WrongClass {
            name: T::NAME,
            expected: T::CLASS_ID,
            found: o.class_id,
        });
    }
    let hash = sf.types.get(o.type_index).map_or(0, |t| t.hash);
    if !T::HASHES.contains(&hash) {
        return Err(Error::HashMismatch {
            name: T::NAME,
            class_id: T::CLASS_ID,
            hash,
            expected: T::HASHES,
        });
    }
    let mut c = Cursor::new(data, o.start, o.start + o.size as usize)?;
    let out = T::decode(&mut c)
        .map_err(|e| io::Error::new(e.kind(), format!("{} path {}: {e}", T::NAME, o.path_id)))?;
    c.finish()?;
    Ok(out)
}

#[cfg(test)]
mod tests;
