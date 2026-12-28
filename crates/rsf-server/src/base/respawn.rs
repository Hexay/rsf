//! Respawning at a bag: the death screen's spawn options (`GetRespawnOptionsForPlayer`) and the
//! `respawn_sleepingbag` / `respawn_sleepingbag_remove` client commands (ServerUserVar).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    RespawnInformationSpawnOptions as SpawnOptions,
    RespawnInformationSpawnOptionsRespawnState as RespawnState,
    RespawnInformationSpawnOptionsRespawnType as RespawnType,
};

use super::bag::{self, Bag, Reset, find_for_player, unlock_seconds, valid_for_player};
use super::flags::{self, RESERVED14};
use crate::combat::state::{CombatState, state};
use crate::entity::bounds::position;
use crate::entity::player::{Player, life};
use crate::entity::respawn::{SpawnPoint, respawn_at};
use crate::entity::{NetId, NetIndex, Networkable, Transform, kill};

/// `BasePlayer.MarkRespawn`'s default delay.
const RESPAWN_DELAY: f32 = 5.0;

/// port: SleepingBag.GetRespawnState — under the ocean at rest (`WaterLevel.Test`: y < 0), else
/// OK (no no-respawn zones).
#[crate::probe::hit]
fn respawn_state(world: &World, b: Entity) -> RespawnState {
    if position(world, b).is_some_and(|p| p.y < 0.0) {
        RespawnState::Underwater
    } else {
        RespawnState::OK
    }
}

/// port: BasePlayer.GetRespawnOptionsForPlayer — each of the player's bags (no static respawn
/// areas, tutorials, deep sea or mobile bags).
#[crate::probe::hit]
pub fn spawn_options(world: &mut World, userid: u64) -> Vec<SpawnOptions> {
    let mut options: Vec<SpawnOptions> = find_for_player(world, userid)
        .into_iter()
        .filter_map(|b| {
            let unlock_seconds = unlock_seconds(world, b, userid);
            let (bg, f, n) = (world.get::<Bag>(b)?, bag::fields(world, b)?, world.get::<Networkable>(b)?);
            let p = position(world, b)?;
            Some(SpawnOptions {
                id: NetworkableId(n.id.0),
                name: Some(bg.nice_name.clone()),
                world_position: rsf_proto::generated::unityengine::Vector3 { x: p.x, y: p.y, z: p.z },
                r#type: RespawnType(if f.is_static { 5 } else { f.respawn_type }),
                unlock_seconds,
                respawn_state: respawn_state(world, b),
                corpse: flags::has(world, b, RESERVED14),
                show_on_compass: bg.show_on_compass,
                favourite: bg.favourite,
                ..Default::default()
            })
        })
        .collect();
    let zones = crate::entity::msg_pool::pooled_nexus_zones(world, options.len());
    options.iter_mut().zip(zones).for_each(|(o, zone)| o.nexus_zone = zone);
    options
}

fn bag_by_id(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

/// port: ConVar.Global.respawn_sleepingbag → SleepingBag.TrySpawnPlayer — the reply, if any.
#[crate::probe::hit]
pub fn respawn_sleepingbag(world: &mut World, player: Entity, args: &str) -> Option<String> {
    let dead = world.get::<Player>(player).is_some_and(|p| p.lifestate == life::DEAD);
    if !dead {
        return None;
    }
    let id = crate::console_args::Args::parse(args).uint64(0, 0);
    if id == 0 {
        return Some("Missing sleeping bag ID".into());
    }
    let now = crate::sim::realtime(world);
    let next = world.get::<CombatState>(player).map_or(f32::NEG_INFINITY, |s| s.next_respawn);
    if now <= next {
        return Some("You can't respawn again so quickly, wait a while".into());
    }
    if !spawn_player(world, player, id) {
        return Some("Couldn't spawn in sleeping bag!".into());
    }
    let now = crate::sim::realtime(world);
    state(world, player).next_respawn = now + RESPAWN_DELAY;
    None
}

/// port: SleepingBag.SpawnPlayer — a ready bag of the player's (`ValidForPlayer` without
/// timers, `unlockTime` past, state OK): `RespawnAt(GetSpawnPos)`, `PostPlayerSpawn`
/// (`SendRespawnOptions`), every bag's `SetBagTimer(Respawned)`, a corpse bag killed.
#[crate::probe::hit]
fn spawn_player(world: &mut World, player: Entity, id: u64) -> bool {
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let now = crate::sim::realtime(world);
    let list = find_for_player(world, userid);
    let Some(b) = bag_by_id(world, id).filter(|&b| {
        list.contains(&b)
            && valid_for_player(world, b, userid, false)
            && world.get::<Bag>(b).is_some_and(|x| x.unlock_time < now)
    }) else {
        return false;
    };
    let b = match crate::plugins::spawn_hooks::bag_respawn(world, player, b) {
        Some(id) => match bag_by_id(world, id) {
            Some(other) => other,
            None => return false,
        },
        None => b,
    };
    if respawn_state(world, b) != RespawnState::OK {
        return false;
    }
    let (Some(f), Some(tf)) = (bag::fields(world, b), world.get::<Transform>(b).copied()) else {
        return false;
    };
    // GetSpawnPos: position + spawnOffset, Quaternion.Euler(0, rotation.eulerAngles.y, 0).
    let o = f.spawn_offset;
    let pos = crate::math::Vec3::new(
        tf.position.x + o[0],
        tf.position.y + o[1],
        tf.position.z + o[2],
    );
    respawn_at(world, player, SpawnPoint { pos, yaw: tf.rotation.y });
    crate::entity::loading::send_respawn_options(world, player);
    for other in list {
        bag::set_bag_timer(world, other, pos.into(), Reset::Respawned, player);
    }
    if flags::has(world, b, RESERVED14) {
        kill::kill(world, b);
    }
    // TODO: clearHostile bags (SetHostileDuration(0)); none in scope sets it.
    true
}

/// port: ConVar.Global.respawn_sleepingbag_favourite → SleepingBag.SetBagFavourite
#[crate::probe::hit]
pub fn respawn_sleepingbag_favourite(world: &mut World, player: Entity, args: &str) -> Option<String> {
    let args = crate::console_args::Args::parse(args);
    let id = args.uint64(0, 0);
    if id == 0 {
        return Some("Missing sleeping bag ID".into());
    }
    let p = world.get::<Player>(player)?;
    if p.lifestate != life::DEAD {
        return Some("Can only modify while dead".into());
    }
    let userid = p.userid;
    let bag = bag_by_id(world, id).filter(|b| find_for_player(world, userid).contains(b))?;
    let mut b = world.get_mut::<Bag>(bag).filter(|b| b.deployer == userid)?;
    b.favourite = args.int(1, 0) != 0;
    crate::entity::loading::send_respawn_options(world, player);
    None
}

/// port: ConVar.Global.respawn_sleepingbag_remove →SleepingBag.DestroyBag — unassigned (a
/// corpse bag killed), the player's options re-sent.
#[crate::probe::hit]
pub fn respawn_sleepingbag_remove(world: &mut World, player: Entity, args: &str) -> Option<String> {
    let id = crate::console_args::Args::parse(args).uint64(0, 0);
    if id == 0 {
        return Some("Missing sleeping bag ID".into());
    }
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let b = bag_by_id(world, id).filter(|b| find_for_player(world, userid).contains(b))?;
    let deployer = world.get::<Bag>(b).map_or(0, |x| x.deployer);
    bag::remove_bag_for_player(world, b, deployer);
    if let Some(mut x) = world.get_mut::<Bag>(b) {
        x.deployer = 0;
    }
    if flags::has(world, b, RESERVED14) {
        kill::kill(world, b);
    } else {
        world.entity_mut(b).insert(crate::entity::NetworkDirty);
    }
    crate::entity::loading::send_respawn_options(world, player);
    None
}
