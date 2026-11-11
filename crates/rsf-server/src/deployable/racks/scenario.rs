//! `rsf.call` on weapon racks and mannequins for `+rsf.scenario` (data/scenarios/racks.txt), with
//! Scenario.cs's overloads: `MountWeapon <item> <player> <cell> <rot>`, `GivePlayerWeapon`,
//! `GivePlayerAllWeapons`, `UnloadWeapon` (`<player> <index>`), `ItemFilter <player> <item>
//! <slot>`, `Server_ChangePose`/`Server_RequestSwap <player>`.

use bevy_ecs::prelude::*;
use rsf_deploy::racks;

use super::{mannequin_env, rack_env, with_mannequin, with_rack};
use crate::deployable::ctx;

/// Scenario.cs FindItem past the tag: `<main|belt|wear>/<slot>` (a player's) or `<slot>` (a
/// storage inventory's) of `e` → the item's uid.
pub fn item_ref(world: &World, e: Entity, s: &str) -> Option<u64> {
    use crate::item::moves::{BELT, MAIN, WEAR};
    let (c, slot) = match s.split_once('/') {
        Some((c, slot)) => (Some([("main", MAIN), ("belt", BELT), ("wear", WEAR)].iter().find(|k| k.0 == c)?.1), slot),
        None => (None, s),
    };
    let slot: i32 = slot.parse().ok()?;
    let c = match c {
        Some(c) => &world.get::<crate::entity::inventory::PlayerInventory>(e)?.containers.0[c],
        None => &world.get::<crate::loot::LootInventory>(e)?.0,
    };
    c.slot(slot).map(|i| c.items[i].uid)
}

fn reply(b: bool) -> String {
    if b { "True".into() } else { "False".into() }
}

/// `None`: not a rack or mannequin method. `tags`: the first two arguments' tagged entities;
/// `items`: the first two arguments as item refs (uids).
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String], tags: [Option<Entity>; 2], items: [Option<u64>; 2]) -> Option<String> {
    let int = |i: usize| args.get(i).and_then(|a| a.parse::<i32>().ok()).unwrap_or(0);
    let [p, second] = tags.map(|t| t.map_or(0, |t| ctx::net_id(world, t)));
    let done = String::new;
    if rack_env::rack_def(world, e).is_some() {
        return Some(match method {
            "MountWeapon" => {
                let (uid, p) = (items[0]?, second);
                reply(with_rack(world, e, |env, r| racks::mount_weapon(env, r, uid, p, int(2), int(3), true))?)
            }
            "GivePlayerWeapon" => {
                with_rack(world, e, |env, r| racks::give_player_weapon(env, r, p, int(1), -1, true, true));
                done()
            }
            "GivePlayerAllWeapons" => {
                with_rack(world, e, |env, r| racks::give_player_all_weapons(env, r, p, int(1)));
                done()
            }
            "UnloadWeapon" => {
                with_rack(world, e, |env, r| racks::unload_weapon(env, r, p, int(1)));
                done()
            }
            _ => return None,
        });
    }
    mannequin_env::mannequin(world, e)?;
    Some(match method {
        "ItemFilter" => {
            let uid = items[1]?;
            let itemid = super::env::WorldEnv::new(world).item_of(uid)?.itemid;
            reply(with_mannequin(world, e, |env, m| racks::item_filter(env, m, p, itemid, int(2)))?)
        }
        "Server_ChangePose" => {
            with_mannequin(world, e, |env, m| racks::change_pose(env, m, p));
            done()
        }
        "Server_RequestSwap" => {
            with_mannequin(world, e, |env, m| racks::request_swap(env, m, p));
            done()
        }
        _ => return None,
    })
}
