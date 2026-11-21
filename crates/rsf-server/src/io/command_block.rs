//! CommandBlock: the command an admin sets (`RPC_SetCommand`), its panel, and the run on a
//! powered rising edge (rsf-io `device::cable::command_io_state_changed` asks for it). The three
//! `commandblock.*` ServerVars are read live from `ConsoleVars`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{CommandBlock as ProtoCommandBlock, Entity as ProtoEntity};

use crate::console::Source;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

/// `currentCommand` / `lastPlayerID` (loaded, or the prefab's command).
#[derive(Component, Debug, Clone, Default)]
pub struct Command {
    pub current: String,
    pub last_player: u64,
}

const DISABLED: (&str, &str) = ("commandblock.disabled.error", "Command blocks are currently disabled");

fn convar(world: &World, name: &str, default: bool) -> bool {
    world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get(name)).map_or(default, crate::conn::convars::to_bool)
}

fn command(world: &World, e: Entity) -> Command {
    world.get::<Command>(e).cloned().unwrap_or_else(|| Command {
        current: ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("currentCommand")?.as_str().map(str::to_owned)).unwrap_or_default(),
        last_player: 0,
    })
}

/// port: CommandBlock.Load
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    if let Some(c) = disk.command_block.as_deref() {
        world.entity_mut(e).insert(Command { current: c.current_command.clone().unwrap_or_default(), last_player: c.last_player_id });
    }
}

/// port: CommandBlock.Save — forDisk: `currentCommand`, `lastPlayerID`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let c = command(world, e);
    msg.command_block = Some(Box::new(ProtoCommandBlock { current_command: Some(c.current), last_player_id: c.last_player }));
}

/// port: CommandBlock.RPC_SetCommand — an admin or developer's command, and them as its player.
#[crate::probe::hit]
pub fn set_command(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !crate::deployable::signs::access::is_admin(world, rpc.player) {
        return Ok(());
    }
    let current = rpc.read().string().or_kick(rpc)?;
    let last_player = world.get::<crate::entity::player::Player>(rpc.player).map_or(0, |p| p.userid);
    world.entity_mut(rpc.target).insert(Command { current, last_player });
    Ok(())
}

/// port: CommandBlock.SERVER_RequestOpenPanel — to an admin or developer: the disabled toast
/// while `commands_enabled` is off, then `CLIENT_OpenPanel(currentCommand)`.
#[crate::probe::hit]
pub fn request_open_panel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !crate::deployable::signs::access::is_admin(world, rpc.player) {
        return Ok(());
    }
    if !convar(world, "commandblock.commands_enabled", false) {
        crate::building::errors::show_toast_overlay(world, rpc.player, DISABLED, true, &[]);
    }
    let current = command(world, rpc.target).current;
    ctx::rpc_player(world, rpc.target, rpc.player, "CLIENT_OpenPanel", Args::new().string(&current));
    Ok(())
}

/// CommandBlock.IOStateChanged's run (its port tag: rsf-io): while `commands_enabled`, a set
/// command runs as the server from the block (`use_player`: as its last player's connection).
#[crate::probe::hit]
pub fn run(world: &mut World, e: Entity) {
    if !convar(world, "commandblock.commands_enabled", false) {
        return;
    }
    let c = command(world, e);
    if c.current.is_empty() {
        return;
    }
    if convar(world, "commandblock.log_executions", true) {
        tracing::info!("Executing \"{}\" via CommandBlock", c.current);
    }
    let mut source = Source::CommandBlock;
    if convar(world, "commandblock.use_player", false)
        && let Some(conn) = crate::admin::find_by_id(world, c.last_player).and_then(|p| crate::admin::conn_of(world, p))
    {
        source = Source::Client(conn);
    }
    crate::console::run_printed(world, &source, &c.current);
}
