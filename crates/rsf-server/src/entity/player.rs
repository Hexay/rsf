//! The player entity: `ServerMgr.SpawnNewPlayer`, `BasePlayer.PlayerInit` and disconnect.

use bevy_ecs::prelude::*;
use rsf_net::TickStream;
use rsf_proto::generated::global::ModelState;

use super::groups::{Subscriber, SubscriberIndex, on_subscription_change, switch_group};
use super::save::send_snapshot;
use super::visibility::{NetworkRange, VisibilityGrid};
use super::{NetId, NetIds, NetIndex, NetworkDirty, Networkable, Transform, global, kill, loading};
use crate::config::ServerConfig;
use crate::math::Vec3;
use crate::net::ConnId;
use crate::world::WorldInfo;
use crate::world::spawn::find_spawn_point;

/// `StringPool.Get("assets/prefabs/player/player.prefab")`.
pub const PLAYER_PREFAB: u32 = 4_108_440_852;

/// `BasePlayer.PlayerFlags` (BasePlayer.cs:163-196), the ones M1 sets.
pub mod flags {
    pub const IS_ADMIN: i32 = 0x4;
    pub const RECEIVING_SNAPSHOT: i32 = 0x8;
    pub const SLEEPING: i32 = 0x10;
    pub const SPECTATING: i32 = 0x20;
    pub const IS_DEVELOPER: i32 = 0x80;
    pub const CONNECTED: i32 = 0x100;
}

/// `BaseCombatEntity.LifeState`.
pub mod life {
    pub const ALIVE: i32 = 0;
}

/// `ModelState.Flag.OnGround` / `Sleeping` (Rust.Data/ModelState.cs:13-14).
pub mod model_flags {
    pub const ON_GROUND: i32 = 4;
    pub const SLEEPING: i32 = 8;
}

/// `BUTTON` (Assembly-CSharp/BUTTON.cs), the ones that end sleeping.
pub mod buttons {
    pub const JUMP: i32 = 0x20;
    pub const DUCK: i32 = 0x40;
    pub const FIRE_PRIMARY: i32 = 0x400;
    pub const FIRE_SECONDARY: i32 = 0x800;
}

/// Who the connection says it is, after auth, and what its ClientReady asked for.
#[derive(Debug, Clone)]
pub struct PlayerIdentity {
    pub userid: u64,
    pub name: String,
    pub auth_level: u32,
    pub global_networking: bool,
}

#[derive(Component, Debug)]
pub struct Player {
    pub userid: u64,
    pub name: String,
    pub flags: i32,
    pub lifestate: i32,
    pub health: f32,
    /// `viewAngles`, degrees.
    pub view_angles: Vec3,
    pub model_state: ModelState,
    pub owner: Option<ConnId>,
    /// `lastReceivedTick` and its decoder.
    pub ticks: TickStream,
    /// `lastTickTime` in sim seconds; `None` until the first Tick.
    pub last_tick_time: Option<f32>,
    /// `PlayerInventory` container uids (main, belt, wear), from the same allocator as net ids.
    pub containers: [NetId; 3],
    /// `serverInput` current and previous buttons (`InputState.Flip`).
    pub buttons: (i32, i32),
    /// `PlayerState.missions` exists (created by EnterGame's wipe; saved for the owner).
    pub missions: bool,
}

impl Player {
    pub fn has(&self, flag: i32) -> bool {
        self.flags & flag != 0
    }

    /// port: BasePlayer.SetPlayerFlag
    pub fn set(&mut self, flag: i32, on: bool) {
        if on {
            self.flags |= flag;
        } else {
            self.flags &= !flag;
        }
    }
}

/// `BaseNetworkable.networkRange` for players.
pub const PLAYER_RANGE: NetworkRange = NetworkRange::Medium;
/// `BasePlayer.StartHealth` is `Random.Range(50, 60)`; M1 uses the midpoint for determinism.
const START_HEALTH: f32 = 55.0;

/// port: ServerMgr.SpawnNewPlayer — M1 collapses vanilla's spawn-dead → PlayerInit → Respawn into
/// one spawn, alive and sleeping, at `FindSpawnPoint` (see docs/server/SERVER.md).
pub fn spawn_new_player(world: &mut World, conn: ConnId, who: PlayerIdentity) -> Entity {
    let hint = world.resource::<ServerConfig>().spawn_hint;
    let position = find_spawn_point(&world.resource::<WorldInfo>().height, hint);
    let (id, containers) = {
        let mut ids = world.resource_mut::<NetIds>();
        (ids.take(), [ids.take(), ids.take(), ids.take()])
    };
    let player = Player {
        userid: who.userid,
        name: who.name.clone(),
        flags: flags::SLEEPING,
        lifestate: life::ALIVE,
        health: START_HEALTH,
        view_angles: Vec3::ZERO,
        // The player prefab's modelState is on the ground: a never-ticked vanilla player's first
        // snapshot has flags 4 (out/tap/25675327, session 2).
        model_state: ModelState {
            flags: model_flags::ON_GROUND,
            ..Default::default()
        },
        owner: None,
        ticks: TickStream::default(),
        last_tick_time: None,
        containers,
        buttons: (0, 0),
        missions: false,
    };
    let net = Networkable {
        id,
        prefab_id: PLAYER_PREFAB,
        group: None,
    };
    let tf = Transform {
        position,
        rotation: Vec3::ZERO,
    };
    let e = world.spawn((net, tf, player)).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    spawn(world, e);
    player_init(world, e, conn, &who);
    tracing::info!(
        "{conn:?} join: Ready — {} with steamid {} spawned as NetworkId {} at {:?}, StartLoading sent",
        who.name,
        who.userid,
        id.0,
        position
    );
    e
}

/// port: BaseNetworkable.Spawn (subset: group assignment) — vanilla spawns a new player with
/// `limitNetworking` and tells the group's existing viewers in RespawnAt's
/// `SendNetworkUpdateImmediate` (ServerMgr.SpawnNewPlayer); M1's collapsed spawn does that here,
/// before PlayerInit, so the owner only gets PlayerInit's own snapshot.
pub fn spawn(world: &mut World, e: Entity) {
    update_network_group(world, e);
    super::network::send_network_update_immediate(world, e);
}

/// port: BaseNetworkable.UpdateNetworkGroup — `net.UpdateGroups(position, networkRange)`, then
/// `GroupChange` to the new group's subscribers when it moved.
pub fn update_network_group(world: &mut World, e: Entity) {
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else {
        return;
    };
    let terrain = world.resource::<WorldInfo>().height.height(pos.x, pos.z);
    let group = world
        .resource::<VisibilityGrid>()
        .group_id(pos, terrain, PLAYER_RANGE);
    let was_spawned = world
        .get::<Networkable>(e)
        .is_some_and(|n| n.group.is_some());
    if switch_group(world, e, group) && was_spawned {
        super::network::send_network_group_change(world, e);
    }
}

/// port: BasePlayer.PlayerInit — owner, flags, subscriber (`net.StartSubscriber`: own group, then
/// the near ring), own snapshot, `net_global`'s snapshot, then RPC StartLoading. No ocean patrol
/// path yet, so no ReceiveCargoPatrolPath (TODO BaseBoat.GenerateOceanPatrolPath).
pub fn player_init(world: &mut World, e: Entity, conn: ConnId, who: &PlayerIdentity) {
    let Some(mut p) = world.get_mut::<Player>(e) else {
        return;
    };
    p.set(flags::CONNECTED, true);
    p.userid = who.userid;
    p.name = who.name.clone();
    p.owner = Some(conn);
    p.last_tick_time = None;
    p.set(flags::RECEIVING_SNAPSHOT, true);
    p.set(flags::IS_ADMIN, who.auth_level != 0);
    world.entity_mut(e).insert(Subscriber::new(conn));
    world.resource_mut::<SubscriberIndex>().0.insert(conn, e);
    on_subscription_change(world, e);
    send_snapshot(world, e, e);
    global::start_sending_snapshot(world, e, who.global_networking);
    loading::start_loading(world, e);
}

/// port: BasePlayer.EndSleeping (flag and network update; no colliders, triggers or invokes).
pub fn end_sleeping(world: &mut World, e: Entity) {
    let Some(mut p) = world
        .get_mut::<Player>(e)
        .filter(|p| p.has(flags::SLEEPING))
    else {
        return;
    };
    p.set(flags::SLEEPING, false);
    world.entity_mut(e).insert(NetworkDirty);
    if let Some(conn) = world.get::<Player>(e).and_then(|p| p.owner) {
        tracing::info!("{conn:?} join: woke up (EndSleeping)");
    }
}

/// port: BasePlayer.OnDisconnected — M1 has no sleepers: the player is killed (despawned) and its
/// subscriber closed (`net.OnDisconnected` → `CloseSubscriber`).
pub fn on_disconnected(world: &mut World, conn: ConnId) {
    let Some(e) = world.resource_mut::<SubscriberIndex>().0.remove(&conn) else {
        return;
    };
    if let Some(sub) = world.entity_mut(e).take::<Subscriber>() {
        let mut groups = world.resource_mut::<super::groups::Groups>();
        for g in sub.subscribed {
            groups.unsubscribe(g, conn);
        }
    }
    kill::kill(world, e);
}
