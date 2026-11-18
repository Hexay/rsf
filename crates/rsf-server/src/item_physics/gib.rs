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

/// `ServerGib._gibName`: its gib source renderer's name.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct GibName(pub String);

/// `HelicopterDebris` cools down (`OnCooledDown`) this long after `ServerInit`.
pub const COOL_DOWN: f32 = 480.0;

/// port: ServerGib.Save — `servergib.gibName` when it has one.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if let Some(n) = world.get::<GibName>(e).filter(|n| !n.0.is_empty()) {
        msg.servergib = Some(Box::new(rsf_proto::generated::protobuf::ServerGib { gib_name: Some(n.0.clone()) }));
    }
}

/// port: HelicopterDebris.ServerInit (a fresh piece; a loaded one keeps its saved flags): on fire
/// until `OnCooledDown`.
#[crate::probe::hit]
pub fn debris_server_init(world: &mut World, e: Entity) {
    crate::base::flags::set_local(world, e, crate::base::flags::ON_FIRE, true);
    crate::entity::invoke::schedule(world, e, crate::entity::invoke::Invoke::DebrisCooledDown, COOL_DOWN);
}

/// port: HelicopterDebris.OnCooledDown
#[crate::probe::hit]
pub fn on_cooled_down(world: &mut World, e: Entity) {
    crate::base::flags::set(world, e, crate::base::flags::ON_FIRE, false);
}

/// The last `CreateGibs` group handed out.
#[derive(Resource, Debug, Default)]
struct GibGroups(u32);

/// A fresh group for one `CreateGibs` call (never 0: 0 is "no group").
pub fn next_group(world: &mut World) -> u32 {
    let mut g = world.get_resource_or_init::<GibGroups>();
    g.0 += 1;
    g.0
}
