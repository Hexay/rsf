//! `SleepingBag`'s `[RPC_Server]` handlers, all `IsVisible(3)` — `Rename`, `AssignToFriend`,
//! `RPC_MakePublic`, `RPC_MakeBed`, `RPC_ShowOnCompass` — and the bag limit
//! (`CanAssignBed`, `Planner`'s `CanBuildBed`).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};

use super::bag::{Bag, fields, find_for_player, is_public, notify_player};
use super::flags::{self, RESERVED3};
use crate::entity::NetworkDirty;
use crate::entity::player::Player;
use crate::truth::Prefabs;

pub const ASSIGN_TO_FRIEND: u32 = 3_057_055_788;
pub const RENAME: u32 = 1_335_950_295;
pub const RPC_MAKE_BED: u32 = 42_669_546;
pub const RPC_MAKE_PUBLIC: u32 = 393_812_086;
pub const RPC_SHOW_ON_COMPASS: u32 = 4_053_585_860;

type Phrase = (&'static str, &'static str);
const BAG_LIMIT: Phrase = ("bag_limit_update", "You are now at {0}/{1} bags");
const BAG_LIMIT_REACHED: Phrase = ("bag_limit_reached", "You have reached your bag limit!");
const ASSIGNED_BAG: Phrase = (
    "assigned_bag_limit",
    "You have been assigned a bag, you are now at {0}/{1} bags",
);
const CANNOT_ASSIGN_NO_PLAYER: Phrase = (
    "cannot_assign_bag_limit_noplayer",
    "You cannot assign a bag to this player, they have reached their bag limit!",
);
const CANNOT_ASSIGN: Phrase = (
    "cannot_assign_bag_limit",
    "You cannot assign {0} a bag, they have reached their bag limit!",
);
const CANNOT_MAKE_BED: Phrase = (
    "cannot_make_bed_limit",
    "You cannot take ownership of the bed, you are at your bag limit",
);
/// `GameTip.Styles`.
const RED_NORMAL: i32 = 1;
const BLUE_LONG: i32 = 2;
const ERROR: i32 = 5;

pub fn rpc_name(id: u32) -> Option<&'static str> {
    Some(match id {
        ASSIGN_TO_FRIEND => "AssignToFriend",
        RENAME => "Rename",
        RPC_MAKE_BED => "RPC_MakeBed",
        RPC_MAKE_PUBLIC => "RPC_MakePublic",
        RPC_SHOW_ON_COMPASS => "RPC_ShowOnCompass",
        _ => return None,
    })
}

fn user(world: &World, player: Entity) -> u64 {
    super::lock::user(world, player)
}

fn player_of(world: &mut World, userid: u64) -> Option<Entity> {
    world
        .query::<(Entity, &Player)>()
        .iter(world)
        .find(|(_, p)| p.userid == userid)
        .map(|(e, _)| e)
}

/// `CanAssignBedResult`: `Ok((count, max))`, `Err(Some((count, max)))` too many, `Err(None)`
/// blocked.
type Assign = Result<(i32, i32), Option<(i32, i32)>>;

/// port: SleepingBag.CanAssignBed — `client.bagassignmode` is 0 (Allowed) for everyone, the map
/// is on and fog of war off, so the limit is `max_sleeping_bags`; `None`: a negative one, no limit.
#[crate::probe::hit]
fn can_assign_bed(world: &World, target: u64, ignore: Option<Entity>) -> Option<Assign> {
    let max = max_sleeping_bags(world);
    if max < 0 {
        return None;
    }
    let mut n = 1;
    for b in find_for_player(world, target) {
        let counts = fields(world, b).is_some_and(|f| f.counts_towards_bag_limit);
        if Some(b) != ignore && counts {
            n += 1;
            if n > max {
                return Some(Err(Some((n, max))));
            }
        }
    }
    Some(Ok((n, max)))
}

fn max_sleeping_bags(world: &World) -> i32 {
    crate::conn::convars::int(world, "server.max_sleeping_bags", 15)
}

/// The bag RPCs' check: only with a positive `max_sleeping_bags` (placing also has it at 0).
fn rpc_limit(world: &World, target: u64, ignore: Option<Entity>) -> Option<Assign> {
    if max_sleeping_bags(world) > 0 { can_assign_bed(world, target, ignore) } else { None }
}

/// port: SleepingBag.GetSleepingBagCount
#[crate::probe::hit]
fn bag_count(world: &World, userid: u64) -> i32 {
    find_for_player(world, userid)
        .into_iter()
        .filter(|&b| fields(world, b).is_some_and(|f| f.counts_towards_bag_limit))
        .count() as i32
}

/// port: SleepingBag.CanBuildBed — a bag's placement toasts the new
/// count (Blue_Long) or refuses at the limit (Red_Normal); `true` to go on.
/// port: Planner.HandleCanBuild
#[crate::probe::hit]
pub fn can_build_bed(world: &mut World, player: Entity, prefab: u32) -> bool {
    let bag = world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is("SleepingBag"));
    if !bag {
        return true;
    }
    match can_assign_bed(world, user(world, player), None) {
        None => true,
        Some(Ok((n, max))) => {
            super::toast_args(world, player, BLUE_LONG, BAG_LIMIT, &[n.to_string(), max.to_string()]);
            true
        }
        Some(Err(_)) => {
            super::toast(world, player, RED_NORMAL, BAG_LIMIT_REACHED);
            false
        }
    }
}

pub fn on_rpc(world: &mut World, player: Entity, bag: Entity, id: u32, args: &[u8]) -> NetResult<()> {
    let mut r = NetReader::new(args);
    let can = crate::loot::pickup::can_interact(world, player);
    let access = can && super::bag_camper::can_access_bed(world, bag, player);
    let Some(f) = fields(world, bag) else {
        return Ok(());
    };
    let deployer = world.get::<Bag>(bag).map_or(0, |b| b.deployer);
    let me = user(world, player);
    match id {
        RENAME if access => rename(world, player, bag, &r.game_string(256)?),
        ASSIGN_TO_FRIEND if can && deployer == me && f.can_reassign_to_friends => {
            assign_to_friend(world, player, bag, r.u64()?);
        }
        RPC_MAKE_PUBLIC if f.can_be_public && access => {
            if deployer == me || crate::privilege::lookup::can_build(world, player) {
                make_public(world, player, bag, r.bool()?);
            }
        }
        RPC_MAKE_BED if f.can_be_public && is_public(world, bag) && access => {
            match rpc_limit(world, me, Some(bag)) {
                Some(Err(_)) => {
                    super::toast(world, player, RED_NORMAL, CANNOT_MAKE_BED);
                    return Ok(());
                }
                Some(Ok((n, max))) => super::toast_args(world, player, BLUE_LONG, BAG_LIMIT, &[n.to_string(), max.to_string()]),
                None => {}
            }
            assign_to_user(world, bag, me, true);
        }
        RPC_SHOW_ON_COMPASS if can && deployer == me => set_shown_on_compass(world, bag, r.bool()?),
        _ => {}
    }
    Ok(())
}

/// port: SleepingBag.Rename — no word filter; empty → "Unnamed Sleeping Bag"; over 24 UTF-16
/// units → the first 22 + "..".
#[crate::probe::hit]
fn rename(world: &mut World, player: Entity, bag: Entity, name: &str) {
    if crate::plugins::interact_hooks::text(world, rsf_plugins::Hook::CanRenameBed, player, bag, name) {
        return;
    }
    let mut s = if name.is_empty() {
        "Unnamed Sleeping Bag".to_owned()
    } else {
        name.to_owned()
    };
    let units: Vec<u16> = s.encode_utf16().collect();
    if units.len() > 24 {
        s = String::from_utf16_lossy(&units[..22]) + "..";
    }
    let deployer = world.get::<Bag>(bag).map_or(0, |b| b.deployer);
    if let Some(mut b) = world.get_mut::<Bag>(bag) {
        b.nice_name = s;
    }
    world.entity_mut(bag).insert(NetworkDirty);
    notify_player(world, deployer);
}

/// port: SleepingBag.AssignToFriend — `UInt64 target` (0 ignored), the limit's toasts.
#[crate::probe::hit]
fn assign_to_friend(world: &mut World, player: Entity, bag: Entity, target: u64) {
    if target == 0 || crate::plugins::interact_hooks::can_assign_bed(world, player, bag, target) {
        return;
    }
    let other = player_of(world, target);
    match rpc_limit(world, target, None) {
        None => {}
        Some(Err(Some(_))) => {
            match other.and_then(|o| world.get::<Player>(o).map(|p| p.name.clone())) {
                None => super::toast(world, player, ERROR, CANNOT_ASSIGN_NO_PLAYER),
                Some(name) => super::toast_args(world, player, ERROR, CANNOT_ASSIGN, &[name]),
            }
            return;
        }
        Some(Err(None)) => return,
        Some(Ok((n, max))) => {
            if let Some(o) = other {
                let a = [n.to_string(), max.to_string()];
                super::toast_args(world, o, BLUE_LONG, ASSIGNED_BAG, &a);
            }
            let mine = bag_count(world, user(world, player)) - 1;
            let a = [mine.to_string(), max.to_string()];
            super::toast_args(world, player, BLUE_LONG, BAG_LIMIT, &a);
        }
    }
    assign_to_user(world, bag, target, true);
}

/// port: SleepingBag.RPC_MakePublic — `Bit public`; making it private takes it (with the
/// limit's toast).
#[crate::probe::hit]
fn make_public(world: &mut World, player: Entity, bag: Entity, public: bool) {
    if public == is_public(world, bag) {
        return;
    }
    flags::set(world, bag, RESERVED3, public);
    if !public {
        let me = user(world, player);
        match rpc_limit(world, me, Some(bag)) {
            None => {}
            Some(Ok((n, max))) => {
                let a = [n.to_string(), max.to_string()];
                super::toast_args(world, player, BLUE_LONG, BAG_LIMIT, &a);
            }
            Some(Err(n)) => {
                let (n, max) = n.unwrap_or_default();
                let a = [n.to_string(), max.to_string()];
                super::toast_args(world, player, BLUE_LONG, CANNOT_MAKE_BED, &a);
                return;
            }
        }
        assign_to_user(world, bag, me, false);
    }
    world.entity_mut(bag).insert(NetworkDirty);
}

/// port: SleepingBag.AssignToUser — compass and favourite cleared, the lists moved, both
/// players told.
#[crate::probe::hit]
pub fn assign_to_user(world: &mut World, bag: Entity, user: u64, send: bool) {
    let Some(old) = world.get::<Bag>(bag).map(|b| b.deployer) else {
        return;
    };
    if let Some(mut b) = world.get_mut::<Bag>(bag) {
        b.deployer = user;
        b.show_on_compass = false;
        b.favourite = false;
    }
    if old != user {
        super::bag::remove_bag_for_player(world, bag, old);
        super::bag::add_bag_for_player(world, bag, user);
    }
    notify_player(world, old);
    notify_player(world, user);
    if send {
        world.entity_mut(bag).insert(NetworkDirty);
    }
}

/// port: SleepingBag.SetShownOnCompass — one compass bag per player.
#[crate::probe::hit]
fn set_shown_on_compass(world: &mut World, bag: Entity, show: bool) {
    let Some(b) = world.get::<Bag>(bag).cloned() else {
        return;
    };
    if show == b.show_on_compass {
        return;
    }
    if show && b.deployer != 0 {
        for other in find_for_player(world, b.deployer) {
            if other != bag && world.get::<Bag>(other).is_some_and(|o| o.show_on_compass) {
                if let Some(mut o) = world.get_mut::<Bag>(other) {
                    o.show_on_compass = false;
                }
                world.entity_mut(other).insert(NetworkDirty);
            }
        }
    }
    if let Some(mut x) = world.get_mut::<Bag>(bag) {
        x.show_on_compass = show;
    }
    world.entity_mut(bag).insert(NetworkDirty);
    notify_player(world, b.deployer);
}
