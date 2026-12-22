//! Server→client RPCs. Names travel as `StringPool.Get(name)`: the manifest's pooled-string hash,
//! looked up case-insensitively (out/truth/25675327/stringpool.json `byName`, lowercase keys).

use crate::math::Vec3;
use crate::net::{ConnId, Outbox, SendInfo};
use rsf_net::RpcMessage;

use super::NetId;

pub const START_LOADING: u32 = 2_808_526_587;
pub const FINISH_LOADING: u32 = 2_811_987_493;
pub const FORCE_VIEW_ANGLES_TO: u32 = 2_929_370_717;
pub const ON_RESPAWN_INFORMATION: u32 = 1_760_224_946;
pub const RECEIVE_FOG_OF_WAR_IMAGES: u32 = 1_125_079_051;
pub const RECEIVE_CARGO_PATROL_PATH: u32 = 1_703_557_393;
pub const CLIENT_SET_PET_PREFAB_ID: u32 = 416_930_135;
pub const UPDATE_RICH_PRESENCE_STATE: u32 = 746_372_041;
pub const CLIENT_RECEIVE_MARKERS: u32 = 2_807_226_359;
/// `BaseEntity.Signal.Gesture`.
pub const SIGNAL_GESTURE: i32 = 12;

/// port: BaseEntity.ClientRPC(RpcTarget,MemoryStream) (RpcTarget.Player) — `u64 entity, u32 name`, then raw args.
#[crate::probe::hit]
pub fn client_rpc(outbox: &mut Outbox, conn: ConnId, entity: NetId, name_id: u32, args: Vec<u8>) {
    let msg = RpcMessage {
        entity: entity.0,
        name_id,
        args,
    };
    outbox.send_payload(conn, &msg, SendInfo::RELIABLE);
}

/// port: BaseEntity.ClientRPC(RpcTarget,MemoryStream) (RpcTarget.NetworkGroup) — every subscriber of the
/// entity's group.
#[crate::probe::hit]
pub fn rpc_to_group(
    world: &mut bevy_ecs::world::World,
    e: bevy_ecs::entity::Entity,
    name_id: u32,
    args: Vec<u8>,
) {
    let Some(net) = world.get::<super::Networkable>(e).cloned() else {
        return;
    };
    let Some(g) = net.group else { return };
    let subs = world
        .resource::<super::groups::Groups>()
        .subscribers(g)
        .to_vec();
    let msg = RpcMessage {
        entity: net.id.0,
        name_id,
        args,
    };
    if let Some(data) = crate::net::encode(&msg) {
        world
            .resource_mut::<Outbox>()
            .broadcast(subs, &data, SendInfo::RELIABLE);
    }
}

/// port: BaseEntity.SignalBroadcast(Signal,string,Connection) — `SignalFromServerEx(int, string,
/// ulong source userid)` to the group, unreliable and immediate.
#[crate::probe::hit]
pub fn signal_broadcast(
    world: &mut bevy_ecs::world::World,
    e: bevy_ecs::entity::Entity,
    signal: i32,
    arg: &str,
    source: u64,
) {
    let mut args = signal.to_le_bytes().to_vec();
    args.extend((arg.len() as u32).to_le_bytes());
    args.extend(arg.as_bytes());
    args.extend(source.to_le_bytes());
    send_signal(world, e, "SignalFromServerEx", args);
}

/// port: BaseEntity.SignalBroadcast(Signal,Connection) — `SignalFromServer(int, ulong source
/// userid)` to the group, unreliable and immediate.
#[crate::probe::hit]
pub fn signal_broadcast_no_arg(world: &mut bevy_ecs::world::World, e: bevy_ecs::entity::Entity, signal: i32, source: u64) {
    let mut args = signal.to_le_bytes().to_vec();
    args.extend(source.to_le_bytes());
    send_signal(world, e, "SignalFromServer", args);
}

fn send_signal(world: &mut bevy_ecs::world::World, e: bevy_ecs::entity::Entity, name: &str, args: Vec<u8>) {
    let Some(net) = world.get::<super::Networkable>(e).cloned() else {
        return;
    };
    let Some(g) = net.group else { return };
    let name_id = world.resource::<crate::truth::StringPool>().get(name);
    let msg = RpcMessage {
        entity: net.id.0,
        name_id,
        args,
    };
    let subs = world
        .resource::<super::groups::Groups>()
        .subscribers(g)
        .to_vec();
    let info = SendInfo {
        method: crate::net::SendMethod::Unreliable,
        priority: crate::net::Priority::Immediate,
        channel: 0,
    };
    if let Some(data) = crate::net::encode(&msg) {
        world.resource_mut::<Outbox>().broadcast(subs, &data, info);
    }
}

/// port: ConsoleSystem.BuildCommand — each argument quoted (`QuoteSafe`).
#[crate::probe::hit]
pub fn build_command(cmd: &str, args: &[String]) -> String {
    let mut s = cmd.to_owned();
    for a in args {
        s.push(' ');
        s.push_str(&crate::console_args::quote_safe(a));
    }
    s
}

/// port: BasePlayer.Command(string,params object[]) →ConsoleNetwork.SendClientCommand (the player's connection).
#[crate::probe::hit]
pub fn command(
    world: &mut bevy_ecs::world::World,
    player: bevy_ecs::entity::Entity,
    cmd: &str,
    args: &[String],
) {
    raw_command(world, player, &build_command(cmd, args));
}

/// port: BasePlayer.Command(string) — a command line sent as built, no argument quoting. A bot
/// (`IsBot`) first runs it as `BotCommand`: IsDeveloper and IsAdmin set; the server-side run of
/// a client command (`note.inv`, …) finds no server command and does nothing.
#[crate::probe::hit]
pub fn raw_command(
    world: &mut bevy_ecs::world::World,
    player: bevy_ecs::entity::Entity,
    line: &str,
) {
    if world.get::<super::player::Player>(player).is_some_and(|p| p.userid < 10_000_000) {
        use super::player::flags::{IS_ADMIN, IS_DEVELOPER};
        super::sash::set_player_flag(world, player, IS_DEVELOPER, true);
        super::sash::set_player_flag(world, player, IS_ADMIN, true);
    }
    send_line(world, player, line);
}

/// port: BasePlayer.SendConsoleCommand — [`command`] without the bot's `BotCommand` run.
#[crate::probe::hit]
pub fn send_console_command(world: &mut bevy_ecs::world::World, player: bevy_ecs::entity::Entity, cmd: &str, args: &[String]) {
    send_line(world, player, &build_command(cmd, args));
}

/// ConsoleNetwork.SendClientCommand to the player's connection, if any.
pub fn send_line(world: &mut bevy_ecs::world::World, player: bevy_ecs::entity::Entity, line: &str) {
    let Some(conn) = world
        .get::<super::player::Player>(player)
        .and_then(|p| p.owner)
    else {
        return;
    };
    let line = rsf_net::ConsoleCommandS2C(line.to_owned());
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &line, SendInfo::RELIABLE);
}

/// `NetworkWriteEx.WriteObject(Vector3)`: three raw f32.
pub fn vector_arg(v: Vec3) -> Vec<u8> {
    [v.x, v.y, v.z]
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect()
}

/// `BaseEntity.ClientRPCList<uint>`: `i32 count`, then each value raw.
pub fn u32_list_arg(values: &[u32]) -> Vec<u8> {
    let mut out = (values.len() as i32).to_le_bytes().to_vec();
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}
