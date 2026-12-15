//! port: Rust.Ai.Gen2.LivestockAnimal.RPC_Lead (`MaxDistance(3)`, `CallsPerSecond(5)`) → `TryLead`, the leading
//! state (`Leading` flag Reserved7 + the `LeadingPlayer` sync var) and `TickLead` on the needs
//! queue. Not ported: the leader's taut-lead slowdown (`SlowLeaderWhenTaut`,
//! `ReleaseLeaderSpeed`: PlayerModifiers are not), the mount stash (`OnFlagsChanged` Busy: no
//! mounting), the FSM's following (pinned with the rest of its movement).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use super::herd::set_networked_flag;
use super::milk::animal_dead;
use crate::base::flags;
use crate::entity::player::{Player, flags as player_flags};
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, Networkable, Transform};

pub const RPC_LEAD: u32 = 3_653_170_552;
/// `LivestockAnimal.Leading`.
pub(super) const LEADING: i32 = flags::RESERVED7;
/// `BaseNPC2.IsMounted` (Busy).
const MOUNTED: i32 = flags::BUSY;
/// `Livestock.leadBreakDistance`.
const LEAD_BREAK_DISTANCE: f32 = 7.0;

pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if msg.name_id != RPC_LEAD {
        return Ok(false);
    }
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, target, msg.name_id) else { return Ok(false) };
    if !crate::rpc_surface::dispatch::conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    let wants = NetReader::new(&msg.args).bool().map_err(|_| RpcError::InHandler("RPC_Lead"))?;
    try_lead(world, player, target, wants);
    Ok(true)
}

fn player_dead(world: &World, p: Entity) -> bool {
    crate::combat::state::is_dead(world, p)
}

fn leader(world: &World, e: Entity) -> Option<Entity> {
    let uid = super::sync::of(world, e).leading;
    world.resource::<NetIndex>().0.get(&NetId(uid)).copied().filter(|&p| world.get::<Player>(p).is_some())
}

/// port: Rust.Ai.Gen2.LivestockAnimal.CanLead (`IsSoreAt` is not ported: never sore).
#[crate::probe::hit]
fn can_lead(world: &World, player: Entity, e: Entity) -> bool {
    !player_dead(world, player)
        && !animal_dead(world, e)
        && !flags::has(world, e, MOUNTED)
        && super::trust::trusts_to_handle(world, player, e)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.TryLead
#[crate::probe::hit]
pub fn try_lead(world: &mut World, player: Entity, e: Entity, wants: bool) -> bool {
    let leading = flags::has(world, e, LEADING);
    if wants && !can_lead(world, player, e) {
        if !leading && !flags::has(world, e, MOUNTED) {
            on_grabbed_by(world, player, e);
        }
        return false;
    }
    // CanStopLead: leading, and by this player.
    if !wants && !(leading && leader(world, e) == Some(player)) {
        return false;
    }
    if !wants {
        stop_leading(world, e);
        return true;
    }
    set_networked_flag(world, e, LEADING, true);
    let uid = world.get::<Networkable>(player).map_or(0, |n| n.id.0);
    super::sync::set_leading(world, e, uid);
    true
}

/// port: Rust.Ai.Gen2.LivestockAnimal.StopLeading (`ReleaseLeaderSpeed`: no player modifiers).
#[crate::probe::hit]
pub fn stop_leading(world: &mut World, e: Entity) {
    set_networked_flag(world, e, LEADING, false);
    super::sync::set_leading(world, e, 0);
}

/// port: Rust.Ai.Gen2.LivestockAnimal.Load's `fromDisk && IsLeading → StopLeading`, before any viewer (the
/// record's flags directly: `Prefabs` is out of the world during the load).
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity) {
    {
        let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e) else { return };
        let Some(b) = r.0.base_entity.as_mut().filter(|b| b.flags & LEADING != 0) else { return };
        b.flags &= !LEADING;
    }
    super::sync::write_leading(world, e, 0);
}

/// port: Rust.Ai.Gen2.LivestockAnimal.OnGrabbedBy — all FSM: the mother's `OnGrabbedAtDependent`, the senses'
/// target, `Provoke` (herd distress) or `Spook`; their effects come with the pinned herd decisions.
#[crate::probe::hit]
pub fn on_grabbed_by(_world: &mut World, _player: Entity, _e: Entity) {}

/// port: Rust.Ai.Gen2.LivestockAnimal.TickLead — the lead breaks when the leader is gone, dead or asleep, or
/// farther than `leadBreakDistance`.
#[crate::probe::hit]
pub fn tick_lead(world: &mut World, e: Entity) {
    if !flags::has(world, e, LEADING) {
        return;
    }
    let Some(p) = leader(world, e).filter(|&p| !player_dead(world, p) && !world.get::<Player>(p).is_some_and(|p| p.has(player_flags::SLEEPING)))
    else {
        stop_leading(world, e);
        return;
    };
    let (Some(a), Some(b)) = (world.get::<Transform>(p), world.get::<Transform>(e)) else { return };
    let (x, y, z) = (a.position.x - b.position.x, a.position.y - b.position.y, a.position.z - b.position.z);
    if (x * x + y * y + z * z).sqrt() > LEAD_BREAK_DISTANCE {
        stop_leading(world, e);
    }
}
