//! ShutterFrame / FlagTogglePhotoFrame: the IO child `SpawnIOEnt` makes is `spawnedIo`, saved as
//! `simpleUID` (`Load` reads it back; ours keeps it in the restored record). Its flag driving the
//! frame (`EntityFlag_ToggleNotify` → `OnFlagToggled`) is not wired: docs/server/DEPLOYABLES.md § Signs.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SimpleUID};

use crate::deployable::ctx;
use crate::entity::saved::Restored;

fn has_io(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "ShutterFrame") || ctx::is(world, e, "FlagTogglePhotoFrame")
}

/// port: ShutterFrame.SpawnIOEnt
/// port: FlagTogglePhotoFrame.SpawnIOEnt
/// — the child (prefab `IoEntity` at `IoEntityAnchor`, parented, spawned) is children.json's
/// (`children::spawn_for`, fresh spawns only, as ServerInit's `!isLoadingSave`); this keeps it as
/// `spawnedIo`.
#[crate::probe::hit]
pub fn link_io(world: &mut World, root: Entity) {
    if !has_io(world, root) {
        return;
    }
    let Some(io) = crate::children::children_of(world, root).into_iter().find(|&c| ctx::is(world, c, "IOEntity")) else {
        return;
    };
    let uid = NetworkableId(ctx::net_id(world, io));
    if let Some(mut r) = world.get_mut::<Restored>(root) {
        r.0.simple_uid = Some(Box::new(SimpleUID { uid }));
    }
}

/// port: ShutterFrame.Save
/// port: FlagTogglePhotoFrame.Save
/// — `simpleUID` = `spawnedIo` (0 without one), network and disk.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if has_io(world, e) {
        let uid = msg.simple_uid.as_ref().map_or(NetworkableId(0), |s| s.uid);
        msg.simple_uid = Some(Box::new(SimpleUID { uid }));
    }
}
