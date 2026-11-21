//! ShutterFrame / FlagTogglePhotoFrame: the IO child `SpawnIOEnt` makes is `spawnedIo`, saved as
//! `simpleUID` (`Load` reads it back; ours keeps it in the restored record). The child's
//! `EntityFlag_ToggleNotify` (bundle: flag On, All, no notFlag, UseEntityParent) drives the frame
//! through `IFlagNotify.OnFlagToggled` on each of its network updates.

use bevy_ecs::prelude::*;
use rsf_deploy::signs::{self, Toggle};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, SimpleUID};

use super::state::{self, WorldEnv};
use super::{fields, sync};
use crate::deployable::ctx;
use crate::entity::saved::Restored;

/// The IO child's `EntityFlag_ToggleNotify`.
#[derive(Component, Debug, Clone, Copy)]
pub struct ToggleNotify(Toggle);

impl Default for ToggleNotify {
    fn default() -> Self {
        let on = crate::base::flags::ON;
        Self(Toggle { flag: on, any: false, not_flag: 0, run_serverside: true, notify: Some(true), has_run_once: false, last_on: false })
    }
}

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
    track(world, io);
    // Spawn's SendNetworkUpdateImmediate: the toggle's first run
    on_send_network_update(world, io);
}

/// A frame's IO child gets its toggle. A restored one's first run waits for its first update after
/// the load (Spawn's sends are skipped while `isLoadingSave`).
pub fn server_init(world: &mut World, e: Entity) {
    if ctx::is(world, e, "IOEntity") && crate::children::parent_of(world, e).is_some_and(|p| has_io(world, p)) {
        track(world, e);
    }
}

fn track(world: &mut World, io: Entity) {
    if world.get::<ToggleNotify>(io).is_none() {
        world.entity_mut(io).insert(ToggleNotify::default());
    }
}

/// The child's network update reaching its toggle (rsf_deploy::signs::on_send_network_update);
/// the parent's `OnFlagToggled` runs after, on the world.
pub fn on_send_network_update(world: &mut World, e: Entity) {
    let Some(&ToggleNotify(mut t)) = world.get::<ToggleNotify>(e) else { return };
    if world.contains_resource::<crate::stability::LoadingSave>() {
        return;
    }
    let flags = ctx::flags(world, e);
    let mut toggled = None;
    signs::on_send_network_update(&mut WorldEnv(world), ctx::net_id(world, e), &mut t, flags, &mut |_, _, s| toggled = Some(s));
    world.entity_mut(e).insert(ToggleNotify(t));
    let (Some(on), Some(p)) = (toggled, crate::children::parent_of(world, e)) else { return };
    if ctx::is(world, p, "ShutterFrame") {
        sync::edit(world, p, |env, s| signs::shutter_flag_toggled(env, s, on));
    } else if ctx::is(world, p, "FlagTogglePhotoFrame") {
        photo_flag_toggled(world, p, on);
    }
}

/// FlagTogglePhotoFrame.OnFlagToggled's `StartSetFlags(SendNetworkUpdate)`: sent when changed.
fn photo_flag_toggled(world: &mut World, p: Entity, on: bool) {
    let Some(mask) = fields::field(world, p, "flagsToToggle").as_ref().and_then(signs::flags_value) else { return };
    let Some(mut s) = state::current(world, p) else { return };
    signs::photo_flag_toggled(&mut WorldEnv(world), &mut s, mask, on);
    ctx::set(world, p, mask, s.flags & mask != 0);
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
