//! A `ServerGib` piece's body (`ServerGib.PhysicsInit`): its gib source renderer's mesh as a
//! convex collider (PhysX: `physx::kinds::Kind::Gib`, worldmodels.bin's gib sources), with the
//! other pieces of the same `CreateGibs` call ignored (`Physics.IgnoreCollision`).

use bevy_ecs::prelude::*;

/// Piece `index` of its prefab's gib source; pieces sharing `group` don't collide.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GibPiece {
    pub index: u16,
    pub group: u32,
}

/// A body `Physics.IgnoreCollision`'d against every piece of one `CreateGibs` group (the heli
/// wreck's flung fireballs).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct IgnoresGibs(pub u32);

/// The last `CreateGibs` group handed out.
#[derive(Resource, Debug, Default)]
struct GibGroups(u32);

/// A fresh group for one `CreateGibs` call (never 0: 0 is "no group").
pub fn next_group(world: &mut World) -> u32 {
    let mut g = world.get_resource_or_init::<GibGroups>();
    g.0 += 1;
    g.0
}
