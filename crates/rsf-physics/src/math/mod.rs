//! Vector math in the three float regimes the game uses: plain f32 (`vec`), Unity native
//! (`unity`, `slerp`) and PhysX (`physx`). Mono's widened managed regime lives in `vanilla`.

pub mod lossy;
pub mod physx;
pub mod px_bounds;
pub(crate) mod px_query;
pub mod slerp;
mod step;
pub mod unity;
mod vec;

pub use vec::{Aabb, Quat, Vec3, inverse_dir, quat, v3};
