//! Client console commands (`ConsoleNetwork.OnClientCommand`): the few M2 runs —
//! `global.teleportpos`, `inventory.give*`, `entity.spawn` and `entid kill` (admin,
//! `ServerVar`), `inventory.endloot`, `craft.*` and `chat.*say` (`ServerUserVar`). Others are
//! ignored, as are commands from a connection without a
//! player; an admin command from a non-admin is `PermissionDenied`, which replies nothing.

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleCommandC2S, ConsoleMessage, Payload};

use super::connection;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::{Player, life};
use crate::math::Vec3;
use crate::net::{ConnId, Outbox, SendInfo};

/// port: ConsoleNetwork.OnClientCommand — a malformed packet is ignored; a non-empty
/// `ReplyWith` goes back as ConsoleMessage (SendClientReply).
pub fn on_client_command(world: &mut World, conn: ConnId, data: &[u8]) {
    let Ok(ConsoleCommandC2S(line)) = ConsoleCommandC2S::decode(data) else {
        return;
    };
    let Some(&player) = world.resource::<SubscriberIndex>().0.get(&conn) else {
        return;
    };
    let line = line.trim();
    let (cmd, args) = line.split_once(' ').unwrap_or((line, ""));
    let admin = connection(world, conn).is_some_and(|c| c.auth_level > 0);
    let name = full_name(cmd);
    let (parent, sub) = name.split_once('.').unwrap_or(("global", name.as_str()));
    let reply = match (parent, sub) {
        ("craft", sub) if crate::craft::console::run(world, conn, player, sub, args) => None,
        ("chat", sub) if super::chat_say::channel(sub).is_some() => {
            if let Some(Some(ch)) = super::chat_say::channel(sub) {
                super::chat_say::say_impl(world, conn, player, ch, args);
            }
            None
        }
        ("global", "teleportpos") if admin => {
            teleportpos(world, player, args);
            None
        }
        ("global", "respawn") => {
            crate::combat::respawn::console_respawn(world, player);
            None
        }
        ("entity", "spawn") if admin => Some(super::admin_entity::spawn(world, args)),
        ("global", "entid") if admin => {
            super::admin_entity::entid(world, args);
            None
        }
        ("server", "save") if admin => {
            crate::persist::save_now(world);
            None
        }
        ("global", "respawn_sleepingbag") => {
            crate::base::respawn::respawn_sleepingbag(world, player, args)
        }
        ("global", "respawn_sleepingbag_remove") => {
            crate::base::respawn::respawn_sleepingbag_remove(world, player, args)
        }
        ("global" | "server", "combatlog" | "combatlog_outgoing") => match combatlog(world, player, args, admin) {
            Some(reply) => Some(reply),
            None => return not_handled(conn, cmd),
        },
        ("inventory", "endloot") => {
            end_loot(world, player);
            None
        }
        ("decay", _) if admin && crate::privilege::UpkeepConvars::owns(&name) => {
            set_upkeep_convar(world, &name, args)
        }
        ("inventory", sub) if admin => match super::give::run(world, player, sub, args) {
            Some(reply) => reply,
            None => return not_handled(conn, cmd),
        },
        _ => return not_handled(conn, cmd),
    };
    if let Some(text) = reply.filter(|t| !t.is_empty()) {
        world
            .resource_mut::<Outbox>()
            .send_payload(conn, &ConsoleMessage(text), SendInfo::RELIABLE);
    }
}

fn not_handled(conn: ConnId, cmd: &str) {
    tracing::debug!("{conn:?} console: {cmd} not handled");
}

/// port: ConsoleSystem.Arg.BuildCommand — a name without a `.` (or with one first) is
/// `global.`; command lookup ignores case.
fn full_name(cmd: &str) -> String {
    let cmd = cmd.to_lowercase();
    match cmd.find('.') {
        Some(i) if i > 0 => cmd,
        _ => format!("global.{cmd}"),
    }
}

/// A `decay.*` `ServerVar` set: the reply is the convar line (`ConsoleSystem.Run`'s
/// `name: "value"`, echoed as typed). A query (no value) or a bad value replies nothing here.
fn set_upkeep_convar(world: &mut World, name: &str, args: &str) -> Option<String> {
    let value = args.trim().trim_matches('"');
    let cfg = &mut world.resource_mut::<crate::config::ServerConfig>().upkeep;
    (!value.is_empty() && cfg.set(name, value).is_ok()).then(|| format!("{name}: \"{value}\""))
}

/// port: ConVar.Server.combatlog — an admin's argument names another player or sleeper
/// (`GetPlayerOrSleeper`); none is "invalid player". `None`: a found player's log, which needs
/// `PlayerStatistics.combat`.
// TODO: CombatLog.Get for the caller's or the named player's log.
fn combatlog(world: &mut World, caller: Entity, args: &str, admin: bool) -> Option<String> {
    let name = args.split_whitespace().next().map(|a| a.trim_matches('"'));
    let target = match name {
        Some(n) if admin => player_or_sleeper(world, n),
        _ => Some(caller),
    };
    target.is_none().then(|| "invalid player".to_owned())
}

/// port: ConsoleSystem.Arg.GetPlayerOrSleeper — by SteamID, else a name starting with `s`.
fn player_or_sleeper(world: &mut World, s: &str) -> Option<Entity> {
    let id = s.parse::<u64>().ok();
    let lower = s.to_lowercase();
    let mut q = world.query::<(Entity, &Player)>();
    let players: Vec<(Entity, u64, String)> = q.iter(world).map(|(e, p)| (e, p.userid, p.name.to_lowercase())).collect();
    players
        .iter()
        .find(|(_, u, _)| Some(*u) == id)
        .or_else(|| players.iter().find(|(_, _, n)| n.starts_with(&lower)))
        .map(|(e, _, _)| *e)
}

/// port: ConVar.Global.teleportpos — `x,y,z` (quotes and ", " allowed) for an alive caller;
/// a malformed position is the origin (`ToVector3`). TODO: the top-of-base/underground flags.
fn teleportpos(world: &mut World, player: Entity, args: &str) {
    let alive = world
        .get::<Player>(player)
        .is_some_and(|p| p.lifestate == life::ALIVE);
    if alive {
        let [x, y, z] = crate::console_args::to_vector3(args.replace(", ", ",").trim().trim_matches('"'));
        crate::entity::antihack::teleport(world, player, Vec3::new(x, y, z));
    }
}

/// port: ConVar.Inventory.endloot — not dead or sleeping: `loot.Clear()`.
fn end_loot(world: &mut World, player: Entity) {
    let ok = world.get::<Player>(player).is_some_and(|p| {
        p.lifestate == life::ALIVE && !p.has(crate::entity::player::flags::SLEEPING)
    });
    if ok {
        crate::loot::panel::clear(world, player);
    }
}
