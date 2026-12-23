//! A new player's life: `ServerMgr.SpawnNewPlayer` (spawn dead → PlayerInit in Limbo →
//! `Respawn`), `RespawnAt` and `StartSleeping` (the fall: `server_fall`).

use bevy_ecs::prelude::*;
use rsf_net::TickStream;
use rsf_proto::generated::global::ModelState;

use super::groups::switch_group;
use super::inventory::{PlayerInventory, give_default_items};
use super::life_story::LifeStory;
use super::network::send_network_update_immediate;
use super::player::{
    PLAYER_PREFAB, Player, PlayerIdentity, flags, life, model_flags, player_init,
    update_network_group,
};
use super::visibility::LIMBO_GROUP;
use super::{NetIds, NetIndex, Networkable, Transform, loading};
use crate::config::ServerConfig;
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;
use crate::net::ConnId;
use crate::sim::SimTime;
use crate::world::WorldInfo;
use crate::world::spawn::find_spawn_point;

/// port: BasePlayer.StartHealth — `Random.Range(50, 60)`, or the recording's (`combat::pins`).
#[crate::probe::hit]
fn start_health(world: &mut World, player: Entity) -> f32 {
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    crate::combat::pins::take_start_health(world, userid)
        .unwrap_or_else(|| crate::rand::range(world, "BasePlayer.StartHealth", 50.0, 60.0))
}

/// `BasePlayer.SpawnPoint`: position and yaw (degrees).
#[derive(Debug, Clone, Copy)]
pub struct SpawnPoint {
    pub pos: Vec3,
    pub yaw: f32,
}

/// port: ServerMgr.FindSpawnPoint — the user's pinned `spawns`, else `rsf.spawnpoint`, else
/// SpawnHandler.GetSpawnPoint (`populate::player_spawn`), else ours' land search from `rsf.spawn`
/// with yaw `Random.Range(0, 360)` as SpawnDistribution.Sample's.
#[crate::probe::hit]
pub fn find_spawn(world: &mut World, userid: u64) -> SpawnPoint {
    let pinned = world.get_resource::<SpawnPins>().and_then(|p| p.spawn_of(userid));
    if let Some([x, y, z, yaw]) = pinned {
        return SpawnPoint { pos: Vec3::new(x, y, z), yaw };
    }
    let cfg = world.resource::<ServerConfig>();
    let (hint, forced) = (cfg.spawn_hint, cfg.spawn_point);
    if forced.is_none() && hint.is_none()
        && let Some((pos, yaw)) = crate::populate::player_spawn::spawn_point(world)
    {
        return SpawnPoint { pos, yaw };
    }
    let pos = match forced {
        Some(([x, y, z], _)) => Vec3::new(x, y, z),
        None => find_spawn_point(&world.resource::<WorldInfo>().height, hint.unwrap_or_default()),
    };
    let yaw = match forced.and_then(|f| f.1) {
        Some(yaw) => yaw,
        None => crate::rand::unpinned_range(world, "ServerMgr.FindSpawnPoint", 0.0, 360.0),
    };
    SpawnPoint { pos, yaw }
}

/// port: ServerMgr.SpawnNewPlayer — created dead at a spawn point, PlayerInit (Limbo), then
/// `Respawn` unless it has respawn options (bags) or a previous life (it died before: it waits
/// dead on its death screen for the `respawn` command); no game mode. `Spawn` under
/// `limitNetworking` puts it in Limbo; clearing the flag (`OnNetworkLimitEnd`, `UpdateNetworkGroup`)
/// moves it to the spawn point's cell (GroupChange to its viewers), and PlayerInit's switch back to
/// Limbo destroys it on them.
/// inlines: BaseNetworkable.Spawn, BasePlayer.ServerInit
#[crate::probe::hit]
pub fn spawn_new_player(world: &mut World, conn: ConnId, who: PlayerIdentity) -> Entity {
    let pinned = world.get_resource_mut::<SpawnPins>().and_then(|mut p| p.take_new_player(who.userid));
    let point = match pinned {
        Some([x, y, z, yaw]) => SpawnPoint { pos: Vec3::new(x, y, z), yaw },
        None => find_spawn(world, who.userid),
    };
    let (id, inventory) = {
        let mut ids = world.resource_mut::<NetIds>();
        let id = ids.take();
        (id, PlayerInventory::server_init(&mut ids))
    };
    let player = Player {
        userid: who.userid,
        name: who.name.clone(),
        to_string_cache: None,
        flags: 0,
        lifestate: life::DEAD,
        health: 0.0,
        view_angles: Vec3::ZERO,
        tick_view_angles: Vec3::ZERO,
        transform_yaw: point.yaw,
        // port: BasePlayer.ServerInit's `eyes.bodyRotation = transform.rotation` (the spawn point's).
        body_rotation: crate::math::unity::builtins::euler3(0.0, point.yaw, 0.0),
        // The player prefab's modelState is on the ground: vanilla's dead first snapshot has 4.
        model_state: ModelState {
            flags: model_flags::ON_GROUND,
            ..Default::default()
        },
        model: Default::default(),
        owner: None,
        ticks: TickStream::default(),
        last_tick_time: None,
        desync_time_raw: 0.0,
        buttons: (0, 0),
        mouse_delta: crate::math::Vec3::ZERO,
        aim_angles: crate::math::Vec3::ZERO,
        missions: false,
        life_story: None,
        parent: None,
        parent_triggers: Default::default(),
        safe_zones: Default::default(),
        ladders: Default::default(),
        underground: Default::default(),
        loot_rads: Default::default(),
        fall: None,
        grid_cell: Some(super::player_grid::cell(point.pos)),
        heavy_landing: false,
        paintball_color: 0,
    };
    let net = Networkable {
        id,
        prefab_id: PLAYER_PREFAB,
        group: None,
        creation_frame: world.resource::<SimTime>().frame,
    };
    let tf = Transform {
        position: point.pos,
        rotation: Vec3::ZERO,
    };
    let e = world.spawn((net, tf, player, inventory)).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    // BasePlayer.ServerInit: EnablePlayerCollider (the next spawn's CheckSphere sees it), metabolism.ServerInit
    super::colliders::refresh_due(world, e, true);
    let shape = super::colliders::PlayerShape::of(world, e);
    world.entity_mut(e).insert(shape);
    crate::plugins::player_hooks::enable_player_collider(world, e);
    crate::metabolism::reset(world, e);
    switch_group(world, e, LIMBO_GROUP);
    update_network_group(world, e);
    super::global::spawn_finished(world, e);
    crate::determinism::spawnlog::spawn_returned(world, e);
    player_init(world, e, conn, &who);
    let options = super::player_clothing::has_respawn_options(world, e);
    let previous = crate::emit::live::player::has_previous_life(world, e);
    if !options && !previous {
        respawn(world, e);
    }
    let at = world
        .get::<Transform>(e)
        .map(|t| t.position)
        .unwrap_or_default();
    tracing::info!(
        "{conn:?} join: Ready — {} with steamid {} spawned as NetworkId {} at {at:?}, StartLoading sent",
        who.name,
        who.userid,
        id.0,
    );
    e
}

/// port: BasePlayer.Respawn
#[crate::probe::hit]
pub fn respawn(world: &mut World, e: Entity) {
    let userid = world.get::<Player>(e).map_or(0, |p| p.userid);
    let mut point = find_spawn(world, userid);
    crate::plugins::spawn_hooks::player_respawn(world, e, &mut point);
    respawn_at(world, e, point);
}

/// port: BasePlayer.RespawnAt — flags, `SetParent(null)` (UpdateNetworkGroup at the old position),
/// transform, `UpdateNetworkGroup` (GroupEnter of the new near ring, GroupChange), StartSleeping, LifeStoryStart, health, GiveDefaultItems,
/// then the snapshot to the group and RPC StartLoading. No metabolism or modifiers yet (TODO);
/// `respawnId` is disk-only. Still at a position where `UpdateNetworkGroup` throws (an
/// `OnInvalidPosition` death there): `SetParent(null)`'s throws after the first flags, the
/// player stays dead and EnterGame follows. Its own `RemovePlayerRigidbody` before StartSleeping
/// is StartSleeping's (`remove_from_triggers`).
/// inlines: BasePlayer.RemovePlayerRigidbody
#[crate::probe::hit]
pub fn respawn_at(world: &mut World, e: Entity, point: SpawnPoint) {
    let throws = world
        .get::<Transform>(e)
        .is_some_and(|tf| super::player::network_group_throws(world, tf.position));
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    p.set(flags::RECEIVING_SNAPSHOT, true);
    if throws {
        p.set(crate::combat::wounded::WOUNDED | crate::combat::wounded::INCAPACITATED, false);
        p.set(crate::entity::sash::DISPLAY_SASH, false);
        world.entity_mut(e).insert(super::NetworkDirty);
        return;
    }
    // `SetParent(null)`: the snapshot below carries it; its UpdateNetworkGroup runs at the old
    // position (a dead joiner: out of Limbo into its SpawnNewPlayer cell, near ring subscribed).
    let was = p.parent.take().map(|p| p.entity);
    crate::children::links::relink(world, e, was, None);
    update_network_group(world, e);
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    p.transform_yaw = point.yaw;
    p.last_tick_time = None;
    let userid = p.userid;
    if let Some(mut pins) = world.get_resource_mut::<SpawnPins>() {
        pins.spawned(userid);
    }
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = point.pos;
    }
    super::colliders::remove_colliders(world, e);
    // Vanilla's EnablePlayerCollider sees Wounded already cleared (ours: on_respawn_at, later).
    world.entity_mut(e).insert(super::colliders::PlayerShape::Standing);
    crate::plugins::player_hooks::enable_player_collider(world, e);
    super::tick_history::reset(world, e);
    super::antihack::respawn(world, e);
    super::force_triggers::force_update_triggers(world, e, true, true, true);
    super::estimated::reset(world, e);
    update_network_group(world, e);
    start_sleeping(world, e);
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.life_story = Some(LifeStory::default());
        p.lifestate = life::ALIVE;
    }
    crate::combat::respawn::on_respawn_at(world, e);
    let health = start_health(world, e);
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.health = health;
    }
    give_default_items(world, e);
    send_network_update_immediate(world, e);
    loading::start_loading(world, e);
    crate::plugins::hooks::player_respawned(world, e);
}

pub const SCHEDULED_DEATH: &str = "BasePlayer.ScheduledDeath";

/// port: BasePlayer.StartSleeping's safe-zone part for a record `Load(fromDisk)` puts to sleep:
/// no trigger holds it while the save loads, so its bounds decide, at 4 × `sleeperhostiledelay`.
/// TODO(exact): ScheduledDeath's action (safezone suicide) is cadence only.
#[crate::probe::hit]
pub fn loaded_sleeper_scheduled_death(world: &mut World, e: Entity) {
    let asleep = world.get::<Player>(e).is_none_or(|p| p.has(flags::SLEEPING));
    let is_player = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|i| i.is("BasePlayer"));
    if !is_player || !asleep || world.get::<super::saved::Restored>(e).is_none() {
        return;
    }
    let n = if crate::world::safe_zone_trigger::in_safe_zone(world, e) {
        1.0
    } else if super::bounds::world_bounds(world, e).is_some_and(|b| crate::world::safe_zones::is_bounds_inside(world, &b)) {
        4.0
    } else {
        return;
    };
    if !super::invoke_handler::is_invoking(world, e, SCHEDULED_DEATH) {
        super::invoke_handler::invoke_randomized(world, e, SCHEDULED_DEATH, crate::clocks::sentry::scan::SLEEPER_HOSTILE_DELAY * n, -1.0, 0.0);
    }
}

/// port: BasePlayer.StartSleeping (flags; `SetServerFall(true)` arms the fall invoke;
/// the `CancelInvoke`s, `inventory.loot.Clear`).
#[crate::probe::hit]
pub fn start_sleeping(world: &mut World, e: Entity) {
    if world.get::<Player>(e).is_none_or(|p| p.has(flags::SLEEPING)) {
        return;
    }
    crate::plugins::hooks::player_sleep(world, e);
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    p.set(flags::SLEEPING, true);
    super::sleep_time::on_start_sleeping(world, e);
    super::inventory_tick::cancel_updates(world, e);
    super::server_fall::set_server_fall(world, e, true);
    crate::metabolism::offline::run_offline_metabolism(world, e, true);
    crate::loot::panel::clear(world, e);
    crate::plugins::player_hooks::player_collider_enable(world, e);
    crate::vehicle::hurt::remove_from_triggers(world, e);
    // botColliderWorkQueue.Remove → OnRemoved (called for any player) → forced refresh: lying down.
    super::colliders::refresh_player_collider(world, e);
    crate::npc::talking::end_active_conversation(world, e);
}
