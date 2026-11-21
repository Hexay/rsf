//! CommandBlock: the command an admin sets (`RPC_SetCommand`), its panel, and the run on a
//! powered rising edge (rsf-io `device::cable::command_io_state_changed` asks for it). The three
//! `commandblock.*` ServerVars are read live from `ConsoleVars`.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};
use rsf_proto::generated::protobuf::{CommandBlock as ProtoCommandBlock, Entity as ProtoEntity};

use crate::console::Source;
use crate::deployable::ctx::{self, Args, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::probe::{V, inventory};
use crate::vector::RpcRead;

pub const TYPE: &str = "CommandBlock";

const DISABLED: (&str, &str) = ("commandblock.disabled.error", "Command blocks are currently disabled");

/// `currentCommand` / `lastPlayerID` (loaded, or the prefab's command).
#[derive(Component, Debug, Clone, Default)]
pub struct Command {
    pub current: String,
    pub last_player: u64,
}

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

/// The RPC table's `RPC_SetCommand`.
pub fn rpc_set_command(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    set_command(world, rpc.player, rpc.target, RpcRead(rpc.args.to_vec())).map_err(|_| rpc.err())
}

/// The RPC table's `SERVER_RequestOpenPanel`.
pub fn rpc_request_open_panel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    request_open_panel(world, rpc.player, rpc.target);
    Ok(())
}

/// port: CommandBlock.RPC_SetCommand — an admin or developer's command, and them as its player.
#[crate::probe::hit]
pub fn set_command(world: &mut World, player: Entity, block: Entity, msg: RpcRead) -> NetResult<()> {
    if !crate::deployable::signs::access::is_admin(world, player) {
        return Ok(());
    }
    let current = NetReader::new(&msg.0).string()?;
    let last_player = world.get::<crate::entity::player::Player>(player).map_or(0, |p| p.userid);
    world.entity_mut(block).insert(Command { current, last_player });
    Ok(())
}

/// port: CommandBlock.SERVER_RequestOpenPanel — to an admin or developer: the disabled toast
/// while `commands_enabled` is off, then `CLIENT_OpenPanel(currentCommand)`.
#[crate::probe::hit]
pub fn request_open_panel(world: &mut World, player: Entity, block: Entity) {
    if !crate::deployable::signs::access::is_admin(world, player) {
        return;
    }
    if !convar(world, "commandblock.commands_enabled", false) {
        crate::building::errors::show_toast_overlay(world, player, DISABLED, true, &[]);
    }
    let current = command(world, block).current;
    ctx::rpc_player(world, block, player, "CLIENT_OpenPanel", Args::new().string(&current));
}

/// CommandBlock.IOStateChanged's run (its port tag: rsf-io): while `commands_enabled`, a set
/// command runs as the server from the block (`use_player`: as its last player's connection).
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

fn update(world: &mut World, e: Entity, f: impl FnOnce(&mut Command)) -> Result<(), String> {
    if !ctx::is(world, e, TYPE) {
        return Err("not a CommandBlock".into());
    }
    let mut c = command(world, e);
    f(&mut c);
    world.entity_mut(e).insert(c);
    Ok(())
}

inventory::submit! {
    crate::watch::Field {
        path: "currentCommand",
        read: |w, e| ctx::is(w, e, TYPE).then(|| V::Str(command(w, e).current)),
        set: Some(|w, e, v| {
            let s = v.as_str().unwrap_or_default().to_owned();
            update(w, e, |c| c.current = s)
        }),
    }
}

inventory::submit! {
    crate::watch::Field {
        path: "lastPlayerID",
        read: |w, e| ctx::is(w, e, TYPE).then(|| V::Int(command(w, e).last_player as i64)),
        set: Some(|w, e, v| {
            let id = v.as_u64().ok_or("not a userid")?;
            update(w, e, |c| c.last_player = id)
        }),
    }
}
