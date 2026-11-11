//! `kick`, `skick`, `kickall`, `ban`, `banid`, `unban` (ConVar/Admin.cs).

use bevy_ecs::prelude::*;

use super::{active_players, conn_of, display_name, find_active, find_by_id, steamid_arg, userid};
use crate::conn::chat::broadcast;
use crate::conn::{connection, kick as net_kick};
use crate::console::Arg;
use crate::console::text::format_seconds_long;
use crate::net::ConnId;
use crate::users::{ServerUsers, UserGroup, cfg, group_of};

const NOT_FOUND: &str = "Player not found";

/// `Arg.GetPlayer(0)` with a connection.
fn target(world: &World, arg: &Arg) -> Option<(Entity, ConnId)> {
    let e = find_active(world, arg.args.0.first()?)?;
    Some((e, conn_of(world, e)?))
}

/// port: ConVar.Admin.kick — broadcast, then kicked "Kicked: <reason>" (no reserved slot: no
/// queue exists).
#[crate::probe::hit]
pub fn kick(world: &mut World, arg: &Arg) -> String {
    let Some((e, conn)) = target(world, arg) else {
        return NOT_FOUND.into();
    };
    let name = display_name(world, e);
    let reason = arg.args.get_or(1, "no reason given");
    broadcast(world, &format!("Kicking {name} ({reason})"), "SERVER", "#eee");
    net_kick(world, conn, &format!("Kicked: {}", arg.args.get_or(1, "No Reason Given")));
    format!("Kicked: {name}")
}

/// port: ConVar.Admin.skick — no broadcast; vanilla's chat record is our log line.
#[crate::probe::hit]
pub fn skick(world: &mut World, arg: &Arg) -> String {
    let Some((e, conn)) = target(world, arg) else {
        return NOT_FOUND.into();
    };
    let name = display_name(world, e);
    tracing::info!("(SILENT) Kicking {name} ({})", arg.args.get_or(1, "no reason given"));
    net_kick(world, conn, &format!("Kicked: {}", arg.args.get_or(1, "No Reason Given")));
    format!("Kicked: {name}")
}

/// port: ConVar.Admin.kickall
#[crate::probe::hit]
pub fn kickall(world: &mut World, arg: &Arg) -> String {
    let reason = format!("Kicked: {}", arg.args.get_or(0, "No Reason Given"));
    for e in active_players(world) {
        if let Some(conn) = conn_of(world, e) {
            net_kick(world, conn, &reason);
        }
    }
    String::new()
}

/// port: ConVar.Admin.TryGetBanExpiry — argument `n` as `GetTimestamp(n, -1)`; the reply suffix
/// " for <duration>" of a timed ban.
#[crate::probe::hit]
fn ban_expiry(arg: &Arg, n: usize, now: i64) -> Result<(i64, String), String> {
    let expiry = arg.args.timestamp(n, -1, now);
    if expiry > 0 && expiry <= now {
        return Err("Expiry time is in the past".into());
    }
    let suffix = if expiry > 0 { format!(" for {}", format_seconds_long(expiry - now)) } else { String::new() };
    Ok((expiry, suffix))
}

/// The family-share owner to ban with `e`: `connection.ownerid` when known and not the user.
fn share_owner(world: &World, e: Entity) -> Option<(u64, u64)> {
    let c = connection(world, conn_of(world, e)?)?;
    (c.owner_id != 0 && c.owner_id != c.user.userid).then_some((c.owner_id, c.user.userid))
}

fn set_ban(world: &mut World, id: u64, name: &str, notes: &str, expiry: i64) {
    world.resource_mut::<ServerUsers>().set(id, UserGroup::Banned, name, notes, expiry);
}

/// port: ConVar.Admin.ban — an online player, banned (with a family-share owner, permanently),
/// saved, broadcast and kicked.
#[crate::probe::hit]
pub fn ban(world: &mut World, arg: &Arg) -> String {
    let Some((e, conn)) = target(world, arg) else {
        return NOT_FOUND.into();
    };
    let id = userid(world, e);
    if group_of(world, id) == UserGroup::Banned {
        return format!("User {id} is already banned");
    }
    let reason = arg.args.get_or(1, "No Reason Given").to_owned();
    let (expiry, sfx) = match ban_expiry(arg, 2, crate::users::now(world)) {
        Ok(x) => x,
        Err(reply) => return reply,
    };
    let name = display_name(world, e);
    set_ban(world, id, &name, &reason, expiry);
    let mut also = String::new();
    if let Some((owner, user)) = share_owner(world, e) {
        also = format!(" and also banned ownerid {owner}");
        let notes = arg.args.get_or(1, &format!("Family share owner of {user}")).to_owned();
        set_ban(world, owner, &name, &notes, -1);
    }
    cfg::save(world);
    broadcast(world, &format!("Kickbanning {name}{sfx} ({reason})"), "SERVER", "#eee");
    net_kick(world, conn, &format!("Banned{sfx}: {reason}"));
    format!("Kickbanned User{sfx}: {id} - {name}{also}")
}

/// port: ConVar.Admin.banid — by SteamID; an online player is named, broadcast and kicked, and
/// a family-share owner banned for as long. Not saved.
#[crate::probe::hit]
pub fn banid(world: &mut World, arg: &Arg) -> String {
    let id = match steamid_arg(arg, 0) {
        Ok(id) => id,
        Err(reply) => return reply,
    };
    let mut name = arg.args.get_or(1, "unnamed").to_owned();
    let reason = arg.args.get_or(2, "no reason").to_owned();
    if group_of(world, id) == UserGroup::Banned {
        return format!("User {id} is already banned");
    }
    let (expiry, sfx) = match ban_expiry(arg, 3, crate::users::now(world)) {
        Ok(x) => x,
        Err(reply) => return reply,
    };
    let mut also = String::new();
    if let Some(e) = find_by_id(world, id) {
        name = display_name(world, e);
        if let Some((owner, user)) = share_owner(world, e) {
            also = format!(" and also banned ownerid {owner}");
            // Vanilla's notes argument here is index 1, the username.
            let notes = arg.args.get_or(1, &format!("Family share owner of {user}")).to_owned();
            set_ban(world, owner, &name, &notes, expiry);
        }
        broadcast(world, &format!("Kickbanning {name}{sfx} ({reason})"), "SERVER", "#eee");
        if let Some(conn) = conn_of(world, e) {
            net_kick(world, conn, &format!("Banned{sfx}: {reason}"));
        }
    }
    set_ban(world, id, &name, &reason, expiry);
    format!("Banned User{sfx}: {id} - \"{name}\" for \"{reason}\"{also}")
}

/// port: ConVar.Admin.unban — not saved.
#[crate::probe::hit]
pub fn unban(world: &mut World, arg: &Arg) -> String {
    let id = match steamid_arg(arg, 0) {
        Ok(id) => id,
        Err(reply) => return reply,
    };
    if group_of(world, id) != UserGroup::Banned {
        return format!("User {id} isn't banned");
    }
    world.resource_mut::<ServerUsers>().remove(id);
    format!("Unbanned User: {id}")
}
