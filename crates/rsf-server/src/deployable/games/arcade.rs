//! BaseArcadeMachine: its host (the seated player) runs the game and the server relays the host's
//! messages to everybody in the machine's `networkTrigger`. The scores live in the `Restored`
//! record's `arcadeMachine`, so Save writes them.

use bevy_ecs::prelude::*;
use rsf_physics::QueryFilter;
use rsf_proto::generated::protobuf::{ArcadeGame, ArcadeMachineScoreEntry, Entity as ProtoEntity};
use rsf_proto::{Limits, Message};

use crate::base::flags::RESERVED6;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::flags_port::{FlagsUpdateMode, start_set_flags};
use crate::entity::player::Player;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::entity::trigger_frame::prefab_trigger;
use crate::physics::Physics;
use crate::vehicle::base_vehicle::{any_mounted, get_driver, player_is_mounted};

const ARCADE: &str = "BaseArcadeMachine";
const MAX_SCORES: usize = 5;
/// `RPC_Server.MaxRepeatedElements(64)`.
const MAX_REPEATED: u32 = 64;

/// port: BaseArcadeMachine.RequestAddScore → AddScore
#[crate::probe::hit]
pub fn add_score(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !player_is_mounted(world, rpc.target, rpc.player) {
        return Ok(());
    }
    let score = rpc.read().i32().or_kick(rpc)?;
    let player_id = ctx::userid(world, rpc.player);
    let display_name = crate::entity::player_state::display_name(world, rpc.player);
    let Some(mut rec) = world.get_mut::<Restored>(rpc.target) else { return Ok(()) };
    let scores = &mut rec.0.arcade_machine.get_or_insert_with(Default::default).scores;
    if scores.len() >= MAX_SCORES && scores.last().is_some_and(|l| score <= l.score) {
        return Ok(());
    }
    scores.push(ArcadeMachineScoreEntry { player_id, display_name, score });
    crate::item::sort::introsort(scores, &mut |a, b| b.score.cmp(&a.score));
    scores.truncate(MAX_SCORES);
    ctx::update(world, rpc.target);
    Ok(())
}

/// port: BaseArcadeMachine.Save — the record is written without scores too.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if ctx::is(world, e, ARCADE) {
        msg.arcade_machine.get_or_insert_with(Default::default);
    }
}

/// port: BaseArcadeMachine.PlayerMounted — `vehicle` is the seat's `VehicleParent`.
#[crate::probe::hit]
pub fn player_mounted(world: &mut World, vehicle: Entity, player: Entity) {
    if ctx::is(world, vehicle, ARCADE) {
        ctx::rpc_player(world, vehicle, player, "BeginHosting", Args::new());
        set_hosted(world, vehicle, true);
    }
}

/// port: BaseArcadeMachine.PlayerDismounted
#[crate::probe::hit]
pub fn player_dismounted(world: &mut World, vehicle: Entity, player: Entity) {
    if !ctx::is(world, vehicle, ARCADE) {
        return;
    }
    ctx::rpc_player(world, vehicle, player, "EndHosting", Args::new());
    set_hosted(world, vehicle, false);
    if !any_mounted(world, vehicle) {
        send_nearby(world, vehicle, "NoHost", &[]);
    }
}

/// `Flag_P1`, on the seats too.
fn set_hosted(world: &mut World, machine: Entity, on: bool) {
    let scope = start_set_flags(world, machine, FlagsUpdateMode::SendNetworkUpdate);
    scope.set(world, RESERVED6, on, true);
    scope.dispose(world);
}

/// A `ClientRPC` to every player in `networkTrigger.entityContents`.
/// TODO(exact): the contents are those of the last physics step, ours those of now.
fn send_nearby(world: &mut World, machine: Entity, name: &str, args: &[u8]) {
    let Some((volume, mask)) = prefab_trigger(world, machine, "ArcadeNetworkTrigger") else { return };
    let mut ids = world.resource::<Physics>().world.overlap_owners(&volume, &QueryFilter::mask(mask));
    ids.sort_unstable();
    for id in ids {
        if let Some(p) = crate::farming::entity_of(world, id).filter(|&p| world.get::<Player>(p).is_some()) {
            ctx::rpc_player(world, machine, p, name, Args(args.to_vec()));
        }
    }
}

fn is_host(world: &mut World, rpc: &Rpc) -> bool {
    get_driver(world, rpc.target) == Some(rpc.player)
}

/// port: BaseArcadeMachine.BroadcastEntityMessage
#[crate::probe::hit]
pub fn broadcast_entity_message(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if is_host(world, rpc) {
        let mut r = rpc.read();
        let id = r.u32().or_kick(rpc)?;
        let text = r.game_string(256).or_kick(rpc)?;
        send_nearby(world, rpc.target, "GetEntityMessage", &Args::new().u32(id).string(&text).0);
    }
    Ok(())
}

/// port: BaseArcadeMachine.DestroyMessageFromHost
#[crate::probe::hit]
pub fn destroy_message_from_host(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if is_host(world, rpc) {
        let id = rpc.read().u32().or_kick(rpc)?;
        send_nearby(world, rpc.target, "DestroyEntity", &Args::new().u32(id).0);
    }
    Ok(())
}

/// port: BaseArcadeMachine.GetSnapshotFromClient — read and written again, not passed through.
#[crate::probe::hit]
pub fn get_snapshot_from_client(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if is_host(world, rpc) {
        let limits = Limits { repeated_elements: Some(MAX_REPEATED), ..Limits::rpc() };
        let game: ArcadeGame = rpc.read().game_proto(limits).or_kick(rpc)?;
        send_nearby(world, rpc.target, "GetSnapshotFromServer", &game.to_bytes().unwrap_or_default());
    }
    Ok(())
}
