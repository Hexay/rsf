//! Group membership (`moderatorid`, `ownerid`, `skipqueueid` and their removals), the ban lists
//! and `server.writecfg` (ConVar/Admin.cs, ConVar/Server.cs).

use bevy_ecs::prelude::*;

use super::{find_by_id, steamid_arg};
use crate::conn::connection_mut;
use crate::console::Arg;
use crate::entity::NetworkDirty;
use crate::entity::player::{Player, flags};
use crate::users::{ServerUsers, UserGroup, cfg, group_of};

/// An online player's `IsAdmin` flag and connection auth level, then `SendNetworkUpdate`.
fn set_admin(world: &mut World, id: u64, level: u32) {
    let Some(e) = find_by_id(world, id) else {
        return;
    };
    let conn = world.get_mut::<Player>(e).and_then(|mut p| {
        p.set(flags::IS_ADMIN, level != 0);
        p.owner
    });
    if let Some(mut c) = conn.and_then(|c| connection_mut(world, c)) {
        c.auth_level = level;
    }
    world.entity_mut(e).insert(NetworkDirty);
}

/// `moderatorid` / `ownerid`: added, saved, an online player promoted.
fn add(world: &mut World, arg: &Arg, group: UserGroup, level: u32) -> String {
    let id = match steamid_arg(arg, 0) {
        Ok(id) => id,
        Err(reply) => return reply,
    };
    let name = arg.args.get_or(1, "unnamed").to_owned();
    let notes = arg.args.get_or(2, "no reason");
    if group == UserGroup::Owner && connection_level(world, arg).is_some_and(|l| l < 2) {
        return "Moderators cannot run ownerid".into();
    }
    if group_of(world, id) == group {
        let what = if group == UserGroup::Owner { "an Owner" } else { "a Moderator" };
        return format!("User {id} is already {what}");
    }
    world.resource_mut::<ServerUsers>().set(id, group, &name, notes, -1);
    cfg::save(world);
    set_admin(world, id, level);
    let what = if group == UserGroup::Owner { "owner" } else { "moderator" };
    format!("Added {what} {name}, steamid {id}")
}

/// `Arg.Connection.authLevel`, `None` for a source without a connection.
fn connection_level(world: &World, arg: &Arg) -> Option<u32> {
    let c = arg.source.connection()?;
    Some(crate::conn::connection(world, c).map_or(0, |c| c.auth_level))
}

/// `removemoderator` / `removeowner`: removed, saved, an online player demoted.
fn remove(world: &mut World, arg: &Arg, group: UserGroup) -> String {
    let id = match steamid_arg(arg, 0) {
        Ok(id) => id,
        Err(reply) => return reply,
    };
    let owner = group == UserGroup::Owner;
    if group_of(world, id) != group {
        return format!("User {id} isn't {}", if owner { "an owner" } else { "a moderator" });
    }
    world.resource_mut::<ServerUsers>().remove(id);
    cfg::save(world);
    set_admin(world, id, 0);
    format!("Removed {}: {id}", if owner { "Owner" } else { "Moderator" })
}

/// port: ConVar.Admin.moderatorid
#[crate::probe::hit]
pub fn moderatorid(world: &mut World, arg: &Arg) -> String {
    add(world, arg, UserGroup::Moderator, 1)
}

/// port: ConVar.Admin.ownerid — refused to a connection below auth level 2.
#[crate::probe::hit]
pub fn ownerid(world: &mut World, arg: &Arg) -> String {
    add(world, arg, UserGroup::Owner, 2)
}

/// port: ConVar.Admin.removemoderator
#[crate::probe::hit]
pub fn removemoderator(world: &mut World, arg: &Arg) -> String {
    remove(world, arg, UserGroup::Moderator)
}

/// port: ConVar.Admin.removeowner
#[crate::probe::hit]
pub fn removeowner(world: &mut World, arg: &Arg) -> String {
    remove(world, arg, UserGroup::Owner)
}

/// port: ConVar.Admin.skipqueueid — not saved. No connection queue exists: data only.
#[crate::probe::hit]
pub fn skipqueueid(world: &mut World, arg: &Arg) -> String {
    let id = match steamid_arg(arg, 0) {
        Ok(id) => id,
        Err(reply) => return reply,
    };
    let name = arg.args.get_or(1, "unnamed").to_owned();
    let notes = arg.args.get_or(2, "no reason");
    match group_of(world, id) {
        g @ (UserGroup::Owner | UserGroup::Moderator | UserGroup::SkipQueue) => {
            format!("User {id} will already skip the queue ({})", g.name())
        }
        UserGroup::Banned => format!("User {id} is banned"),
        UserGroup::None => {
            world.resource_mut::<ServerUsers>().set(id, UserGroup::SkipQueue, &name, notes, -1);
            format!("Added skip queue permission for {name} ({id})")
        }
    }
}

/// port: ConVar.Admin.removeskipqueue — not saved.
#[crate::probe::hit]
pub fn removeskipqueue(world: &mut World, arg: &Arg) -> String {
    let id = match steamid_arg(arg, 0) {
        Ok(id) => id,
        Err(reply) => return reply,
    };
    match group_of(world, id) {
        g @ (UserGroup::Owner | UserGroup::Moderator) => {
            format!("User is a {}, cannot remove skip queue permission with this command", g.name())
        }
        UserGroup::SkipQueue => {
            world.resource_mut::<ServerUsers>().remove(id);
            format!("Removed skip queue permission: {id}")
        }
        _ => "User does not have skip queue permission".into(),
    }
}

fn bans(world: &World, f: impl Fn(&ServerUsers, i64) -> String) -> String {
    f(world.resource::<ServerUsers>(), crate::users::now(world))
}

/// port: ConVar.Admin.banlist
#[crate::probe::hit]
pub fn banlist(world: &mut World, _: &Arg) -> String {
    bans(world, |u, now| u.ban_list_string(false, now))
}

/// port: ConVar.Admin.banlistex
#[crate::probe::hit]
pub fn banlistex(world: &mut World, _: &Arg) -> String {
    bans(world, |u, now| u.ban_list_string_ex(now))
}

/// port: ConVar.Admin.listid
#[crate::probe::hit]
pub fn listid(world: &mut World, _: &Arg) -> String {
    bans(world, |u, now| u.ban_list_string(true, now))
}

/// port: ConVar.Server.writecfg — `ServerUsers.Save`.
// TODO: serverauto.cfg (`SaveToConfigString`: every Saved ServerAdmin variable).
#[crate::probe::hit]
pub fn writecfg(world: &mut World, _: &Arg) -> String {
    cfg::save(world);
    "Config Saved".into()
}
