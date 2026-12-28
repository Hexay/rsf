//! Client console commands (`ConsoleNetwork.OnClientCommand`) through `console::run`, and the
//! commands that act on the caller's player: `global.teleportpos`, `inventory.give*`,
//! `entity.spawn`, `entid kill`, `injure`, `recover` (admin, `ServerVar`), `kill` (`combat::commands`), `inventory.endloot`, `craft.*`, `chat.*say`
//! (`ServerUserVar`). Commands from a connection without a player are ignored; an admin command
//! from a non-admin is `PermissionDenied`, which replies nothing.

use bevy_ecs::prelude::*;
use rsf_net::{ConsoleCommandC2S, ConsoleMessage, Payload};

use crate::console::{Arg, Source};
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::{Player, life};
use crate::math::Vec3;
use crate::net::{ConnId, Outbox, SendInfo};

/// port: ConsoleNetwork.OnClientCommand — a malformed packet is ignored; a non-empty
/// `ReplyWith` goes back as ConsoleMessage (SendClientReply).
#[crate::probe::hit]
pub fn on_client_command(world: &mut World, conn: ConnId, data: &[u8]) {
    let Ok(ConsoleCommandC2S(line)) = ConsoleCommandC2S::decode(data) else {
        return;
    };
    let Some(&player) = world.resource::<SubscriberIndex>().0.get(&conn) else {
        return;
    };
    if crate::plugins::server_hooks::client_command(world, player, &line) {
        return;
    }
    let reply = crate::console::run(world, &Source::Client(conn), &line);
    if reply.is_none() {
        tracing::debug!("{conn:?} console: {} not handled", line.trim());
    }
    if let Some(text) = reply.filter(|t| !t.is_empty()) {
        world
            .resource_mut::<Outbox>()
            .send_payload(conn, &ConsoleMessage(text), SendInfo::RELIABLE);
    }
}

/// The commands that need the caller's player: `None` when `arg` is none of them, else the
/// optional reply.
pub fn run_player(world: &mut World, conn: ConnId, arg: &Arg, admin: bool) -> Option<Option<String>> {
    let player = *world.resource::<SubscriberIndex>().0.get(&conn)?;
    let args = arg.full.as_str();
    Some(match arg.parts() {
        ("craft", sub) if crate::craft::console::run(world, conn, player, sub, args) => None,
        ("chat", sub) if super::chat_say::channel(sub).is_some() => {
            match super::chat_say::channel(sub) {
                Some(Some(super::chat_say::Channel::Global)) => super::chat_say::say(world, conn, player, args),
                Some(Some(ch)) => super::chat_say::say_impl(world, conn, player, ch, args),
                _ => {}
            }
            None
        }
        ("player", sub) if super::cinematic::run(world, player, sub, arg) => None,
        ("cui", sub) => return super::cui::run(world, conn, sub),
        ("global", "teleportpos") if admin => {
            teleportpos(world, player, args);
            None
        }
        ("player", "abandonmission") => {
            crate::missions::abandon_active_mission(world, player);
            None
        }
        ("vehicle", "swapseats") => {
            crate::vehicle::swap::try_move_player_to_seat(world, player, -1);
            None
        }
        ("vehicle", "swaptoseat") => {
            crate::vehicle::swap::try_move_player_to_seat(world, player, arg.args.int(0, -1));
            None
        }
        ("global", "respawn") => {
            crate::combat::respawn::console_respawn(world, player);
            None
        }
        ("global", "kill") => {
            crate::combat::commands::kill(world, player);
            None
        }
        ("apartment", "scheduleddeath") if admin => {
            crate::entity::scheduled_death::scheduled_death(world, player);
            None
        }
        ("global", "injure") if admin => {
            crate::combat::commands::injure(world, player);
            None
        }
        ("global", "recover") if admin => {
            crate::combat::commands::recover(world, player);
            None
        }
        ("global", "breakitem") if admin => {
            crate::entity::on_broken::break_active_item(world, player);
            None
        }
        ("entity", "spawn") if admin => Some(super::admin_entity::spawn(world, args)),
        ("growableentity", "growall") if admin => {
            crate::farming::admin::grow_all(world, player);
            None
        }
        ("growableentity", "killall") if admin => {
            crate::farming::admin::kill_all(world, player);
            None
        }
        ("ridablehorse", "setforsale") if admin => {
            crate::vehicle::horse_claim::set_for_sale_command(world, player);
            None
        }
        ("global", "sleep") if admin => {
            crate::combat::commands::sleep(world, player);
            None
        }
        ("global", "entid") if admin => {
            super::admin_entity::entid(world, args);
            None
        }
        ("global", "respawn_sleepingbag") => {
            crate::base::respawn::respawn_sleepingbag(world, player, args)
        }
        ("global", "respawn_sleepingbag_remove") => {
            crate::base::respawn::respawn_sleepingbag_remove(world, player, args)
        }
        ("global", "respawn_sleepingbag_favourite") => {
            crate::base::respawn::respawn_sleepingbag_favourite(world, player, args)
        }
        ("note", "update") => {
            crate::item::note::update(world, player, args);
            None
        }
        ("global" | "server", "combatlog" |"combatlog_outgoing") => combatlog(world, player, args, admin),
        ("relationshipmanager", sub) => crate::teams::console::run(world, player, sub, args, admin)?,
        ("inventory", "endloot") => {
            end_loot(world, player);
            None
        }
        ("inventory", "lighttoggle") => {
            crate::entity::lights::lighttoggle_sv(world, player);
            None
        }
        ("inventory", sub) if admin => super::give::run(world, player, sub, args).flatten(),
        _ => return None,
    })
}

/// port: ConVar.Server.combatlog — an admin's argument names another player or sleeper
/// (`GetPlayerOrSleeper`); none is "invalid player". `None`: a found player's log, which needs
/// `PlayerStatistics.combat`.
// TODO: CombatLog.Get for the caller's or the named player's log.
#[crate::probe::hit]
fn combatlog(world: &mut World, caller: Entity, args: &str, admin: bool) -> Option<String> {
    let name = args.split_whitespace().next().map(|a| a.trim_matches('"'));
    let target = match name {
        Some(n) if admin => crate::admin::find_awake_or_sleeping(world, n),
        _ => Some(caller),
    };
    target.is_none().then(|| "invalid player".to_owned())
}

/// port: ConVar.Global.teleportpos — `x,y,z` (quotes and ", " allowed) for an alive caller;
/// a malformed position is the origin (`ToVector3`). TODO: the top-of-base/underground flags.
#[crate::probe::hit]
fn teleportpos(world: &mut World, player: Entity, args: &str) {
    let alive = world.get::<Player>(player).is_some() && crate::combat::health_port::is_alive(world, player);
    if alive {
        let [x, y, z] = crate::console_args::to_vector3(args.replace(", ", ",").trim().trim_matches('"'));
        crate::entity::antihack::teleport(world, player, Vec3::new(x, y, z));
    }
}

/// port: ConVar.Inventory.endloot — not dead or sleeping: `loot.Clear()`.
#[crate::probe::hit]
fn end_loot(world: &mut World, player: Entity) {
    let ok = world.get::<Player>(player).is_some_and(|p| {
        p.lifestate == life::ALIVE && !crate::entity::player_flags::is_sleeping(world, player)
    });
    if ok {
        crate::loot::panel::clear(world, player);
    }
}
