//! `PatternFirework` (the pattern mortar): its designer RPCs. `Design` and `ShellFuseLength` are
//! kept in the record's `patternFirework` (`entity::class_saves` writes them).

use bevy_ecs::prelude::*;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{PatternFirework, PatternFireworkDesign};

use super::entities_port::{FUSE_MEDIUM, pattern_firework_save};
use crate::deployable::Handler;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::privilege::lookup::{entity_obb, privilege_at};

/// `RPC_Server.MaxRepeatedElements(35)`.
const MAX_REPEATED: u32 = 35;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "PatternFirework.StartOpenDesigner" => start_open_designer,
        "PatternFirework.ServerSetFireworkDesign" => server_set_firework_design,
        "PatternFirework.SetShellFuseLength" => set_shell_fuse_length,
        _ => return None,
    })
}

/// The record's `Design` and `ShellFuseLength`; without one, ServerInit's medium fuse.
pub fn state_of(world: &World, e: Entity) -> PatternFirework {
    let saved = world.get::<Restored>(e).and_then(|r| r.0.pattern_firework.as_deref());
    match saved {
        Some(p) => pattern_firework_save(p.design.as_deref(), p.shell_fuse_length),
        None => pattern_firework_save(None, FUSE_MEDIUM),
    }
}

fn store(world: &mut World, e: Entity, set: impl FnOnce(&mut PatternFirework)) {
    let mut p = state_of(world, e);
    set(&mut p);
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.pattern_firework = Some(Box::new(p));
    }
    ctx::update_now(world, e);
}

/// port: PatternFirework.PlayerCanModify
#[crate::probe::hit]
fn player_can_modify(world: &mut World, e: Entity, player: Entity) -> bool {
    if !crate::loot::pickup::can_interact(world, player) {
        return false;
    }
    let privilege = entity_obb(world, e).and_then(|o| privilege_at(world, &o, None));
    privilege.is_none_or(|p| crate::base::lock::entity_can_open(world, p, player))
}

/// port: PatternFirework.StartOpenDesigner (guards IsVisible(3), CallsPerSecond(5))
#[crate::probe::hit]
fn start_open_designer(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if player_can_modify(world, rpc.target, rpc.player) {
        ctx::rpc_player(world, rpc.target, rpc.player, "OpenDesigner", Args::new());
    }
    Ok(())
}

/// port: PatternFirework.ServerSetFireworkDesign (guards IsVisible(3), CallsPerSecond(5),
/// MaxRepeatedElements(35)) — the stars past `MaxStars` cut, positions and colours clamped.
#[crate::probe::hit]
fn server_set_firework_design(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !player_can_modify(world, rpc.target, rpc.player) {
        return Ok(());
    }
    let limits = Limits { repeated_elements: Some(MAX_REPEATED), ..Limits::rpc() };
    let mut design: PatternFireworkDesign = rpc.read().game_proto(limits).or_kick(rpc)?;
    let max = ctx::prefab(world, rpc.target).and_then(|p| p.fields.base.firework.as_ref()).map_or(0, |f| f.max_stars);
    design.stars.truncate(max);
    for s in &mut design.stars {
        s.position.x = s.position.x.clamp(-1.0, 1.0);
        s.position.y = s.position.y.clamp(-1.0, 1.0);
        for c in [&mut s.color.r, &mut s.color.g, &mut s.color.b] {
            *c = c.clamp(0.0, 1.0);
        }
        s.color.a = 1.0;
    }
    design.edited_by = ctx::userid(world, rpc.player);
    store(world, rpc.target, |p| p.design = Some(Box::new(design)));
    Ok(())
}

/// port: PatternFirework.SetShellFuseLength (guards IsVisible(3), CallsPerSecond(5))
#[crate::probe::hit]
fn set_shell_fuse_length(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if player_can_modify(world, rpc.target, rpc.player) {
        let fuse = rpc.read().i32().or_kick(rpc)?.clamp(0, 2);
        store(world, rpc.target, |p| p.shell_fuse_length = fuse);
    }
    Ok(())
}
