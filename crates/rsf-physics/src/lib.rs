//! Server physics queries (raycast, spherecast, overlap) over terrain, prefab colliders and
//! entity colliders, with Unity layer masks. Queries only — no rigid bodies yet. See
//! docs/physics/PHYSICS.md and docs/design/M2.md.

mod bvh;
pub mod game;
pub mod layers;
pub mod library;
pub mod math;
pub mod mesh;
mod narrow;
pub mod pruner_aabb;
pub mod pruner_b2;
pub mod rigid;
pub mod shape;
pub mod terrain;
pub mod vanilla;
pub mod water;
mod world;

pub use math::{Aabb, Quat, Vec3, quat, v3};
pub use narrow::gjk::Obb;
pub use narrow::sphere_box::sweep_sphere_box;
pub use shape::{Collider, Geom, Owner, PxSegment, Volume};
pub use terrain::Terrain;
pub use world::{ColliderRef, DynamicHandle, Hit, MapBuild, MapPlacement, OwnersCache, PhysicsWorld, QueryFilter, StaticTree, TreeStats, TriggerRef, Visit, WorldStats, map_placements};
