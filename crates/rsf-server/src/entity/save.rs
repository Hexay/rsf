//! Network snapshots: the `Save(SaveInfo)` chain for a viewer, and `SendAsSnapshot`.
//! Field choices are checked against a vanilla owner snapshot in docs/server/SERVER.md.

use bevy_ecs::prelude::*;
use rsf_net::Entities;
use rsf_proto::generated::global::{ItemId, ModelState, NetworkableId};
use rsf_proto::generated::protobuf::{
    BaseCombat, BaseEntity, BaseNetworkable, BasePlayer, Entity as ProtoEntity, Missions,
    PlayerMetabolism, PlayerModifiers,
};

use super::groups::Subscriber;
use super::held::{Held, save_held};
use super::inventory::PlayerInventory;
use super::player::{Player, flags, model_flags};
use super::saved::{LimitNetworking, Restored};
use super::{Networkable, Transform};
use crate::net::{ConnId, Outbox, SendInfo};
use crate::sim::SimTime;

/// The part of `SaveInfo` the server needs: who receives it, the snapshot time and frame, and
/// `forDisk` (the `.sav` form, `persist`; `for_connection` is then [`SaveInfo::NO_CONNECTION`]).
#[derive(Debug, Clone, Copy)]
pub struct SaveInfo {
    pub for_connection: ConnId,
    pub time: f32,
    pub frame: u64,
    pub for_disk: bool,
}

impl SaveInfo {
    /// `forConnection == null`: matches no connection.
    pub const NO_CONNECTION: ConnId = ConnId(u64::MAX);

    /// `GetSaveCache`'s `SaveInfo { forDisk = true }`.
    pub fn disk(time: f32, frame: u64) -> Self {
        Self {
            for_connection: Self::NO_CONNECTION,
            time,
            frame,
            for_disk: true,
        }
    }
}

/// The whole `Save` chain for one networkable as `info.for_connection` sees it, or its disk form
/// (`persist::disk` brackets the parts; a part with disk-only fields branches on `for_disk`).
pub fn save(world: &World, e: Entity, info: SaveInfo) -> Option<ProtoEntity> {
    let net = world.get::<Networkable>(e)?;
    let mut msg = world
        .get::<Restored>(e)
        .map(|r| r.0.clone())
        .unwrap_or_default();
    if info.for_disk {
        crate::persist::disk::begin(world, e, &mut msg);
    }
    save_base_networkable(net, info, &mut msg);
    let real = crate::sim::real_time(world, info.time);
    stamp_times(&mut msg, info, world.get::<PinnedEngineTime>(e).map_or(real, |p| p.0));
    if let Some(env) = msg.environment.as_mut()
        && let Some(dt) = crate::metabolism::tod::save_binary(world, info.time)
    {
        env.date_time = dt;
    }
    if let Some(tf) = world.get::<Transform>(e) {
        save_base_entity(tf, info, &mut msg);
    }
    if let Some(h) = world.get::<Held>(e) {
        save_held(world, e, h, &mut msg);
        super::held::save_map(world, e, &mut msg);
        crate::guns::magazine::save(world, e, info, &mut msg);
    }
    super::world_item::save_world_item(world, e, &mut msg);
    crate::weapons::save(world, e, &mut msg);
    crate::stability::save(world, e, &mut msg);
    crate::building::save(world, e, &mut msg);
    crate::combat::corpse::save(world, e, &mut msg);
    crate::combat::drop_container::save(world, e, &mut msg);
    crate::privilege::save(world, e, info, &mut msg);
    crate::base::save(world, e, info, &mut msg);
    crate::deployable::save(world, e, info, &mut msg);
    crate::io::save::save(world, e, info, &mut msg);
    crate::loot::hackable::save(world, e, info, &mut msg);
    crate::npc::save(world, e, info.time, &mut msg);
    crate::events::heli::save(world, e, &mut msg);
    if let Some(p) = world.get::<Player>(e) {
        if !info.for_disk && let Some(b) = msg.base_entity.as_deref_mut() {
            b.rot = p.network_rotation().proto();
        }
        // port: BaseEntity.Save's `localPosition` and `ParentInfo`; the disk form keeps the world
        // pose (our loader does not re-parent players).
        if !info.for_disk && let Some(par) = p.parent {
            if let Some(b) = msg.base_entity.as_deref_mut() {
                b.pos = crate::math::Vec3::from(par.local).proto();
            }
            msg.parent = Some(Box::new(rsf_proto::generated::protobuf::ParentInfo {
                uid: NetworkableId(par.uid),
                bone: 0,
            }));
        }
        save_base_combat(p, &mut msg);
        let viewer_admin = !info.for_disk
            && world
                .get_resource::<super::groups::SubscriberIndex>()
                .and_then(|s| s.0.get(&info.for_connection))
                .and_then(|&v| world.get::<Player>(v))
                .is_some_and(|v| v.has(flags::IS_ADMIN));
        save_base_player(p, world.get::<PlayerInventory>(e), info, viewer_admin, &mut msg);
        let unredacted = info.for_disk || viewer_admin || p.owner == Some(info.for_connection);
        if let Some(bp) = msg.base_player.as_deref_mut() {
            bp.current_team = crate::teams::saved_current_team(world, p.userid, unredacted);
        }
        crate::clans::save(world, e, info, &mut msg);
        if let Some(bp) = msg.base_player.as_mut()
            && bp.metabolism.is_some()
        {
            bp.metabolism = Some(Box::new(crate::combat::metabolism::save(world, e)));
        }
    }
    crate::vehicle::save(world, e, info, &mut msg);
    crate::clocks::save(world, e, &mut msg);
    if info.for_disk {
        crate::persist::disk::finish(world, e, info, &mut msg);
    }
    Some(msg)
}

/// The per-send clocks of restored entities: `harborCrane.time = GetNetworkTime`
/// (HarborCraneContainerPickup.Save) and `environment.engineTime = RealTimeSinceStartup`
/// (EnvSync.Save; ours is `sim::real_time`, or [`PinnedEngineTime`]); `dateTime`:
/// `metabolism::tod`.
fn stamp_times(msg: &mut ProtoEntity, info: SaveInfo, engine_time: f32) {
    // Only HarborCraneContainerPickup writes it: the other cranes' records load without one.
    if let Some(h) = msg.harbor_crane.as_mut().filter(|h| h.time != 0.0) {
        h.time = info.time;
    }
    if let Some(env) = msg.environment.as_mut() {
        env.engine_time = engine_time;
    }
}

/// The fidelity director's fixed `environment.engineTime` (the client's cloud-scroll clock).
#[derive(Component, Debug, Clone, Copy)]
pub struct PinnedEngineTime(pub f32);

/// port: BaseNetworkable.Save
#[crate::probe::hit]
fn save_base_networkable(net: &Networkable, info: SaveInfo, msg: &mut ProtoEntity) {
    msg.base_networkable = Some(Box::new(BaseNetworkable {
        uid: NetworkableId(net.id.0),
        group: net.group.unwrap_or(0),
        prefab_id: net.prefab_id,
    }));
    msg.created_this_frame = !info.for_disk && net.creation_frame == info.frame;
}

/// port: BaseEntity.Save — the pose over what the entity carries; `time` (and `scale`, cleared
/// by `persist::disk::begin`) are network-only.
#[crate::probe::hit]
fn save_base_entity(tf: &Transform, info: SaveInfo, msg: &mut ProtoEntity) {
    let b = msg
        .base_entity
        .get_or_insert_with(|| Box::new(BaseEntity::default()));
    b.pos = tf.position.proto();
    b.rot = tf.rotation.proto();
    b.time = if info.for_disk { 0.0 } else { info.time };
}

/// port: BaseEntity.ShouldNetworkTo — a `limitNetworking` entity reaches only its parent player;
/// players and what they hold go through server occlusion.
#[crate::probe::hit]
pub fn should_network_to(world: &World, target: Entity, viewer: Entity) -> bool {
    if world.get::<LimitNetworking>(target).is_none() {
        return crate::occlusion::network_to(world, target, viewer);
    }
    let parent = world
        .get::<Held>(target)
        .and_then(|h| h.owner.map(|o| o.0))
        .or_else(|| {
            world
                .get::<Restored>(target)
                .and_then(|r| r.0.parent.as_deref().map(|p| p.uid.0))
        });
    let viewer_id = world.get::<Networkable>(viewer).map(|n| n.id.0);
    parent.is_some() && parent == viewer_id
}

/// port: BaseCombatEntity.Save
#[crate::probe::hit]
fn save_base_combat(p: &Player, msg: &mut ProtoEntity) {
    msg.base_combat = Some(Box::new(BaseCombat {
        state: p.lifestate,
        health: p.health,
        ..Default::default()
    }));
}

/// port: BasePlayer.Save — owner (`net.connection == info.forConnection`) gets metabolism,
/// modifiers, the main container and the cached missions; everyone else gets the flag/health
/// redactions (an admin viewer still sees health and the spectating flag). `heldEntity` is
/// `svActiveItemID`.
#[crate::probe::hit]
fn save_base_player(
    p: &Player,
    inv: Option<&PlayerInventory>,
    info: SaveInfo,
    viewer_admin: bool,
    msg: &mut ProtoEntity,
) {
    let owner = p.owner == Some(info.for_connection);
    let mut bp = BasePlayer {
        userid: p.userid,
        name: Some(p.name.clone()),
        player_flags: p.flags,
        // Not admin/developer: the skin overrides are -1 (BasePlayer.Save).
        skin_col: -1.0,
        skin_tex: -1.0,
        skin_mesh: -1.0,
        model_state: Some(Box::new(update_model_state(p))),
        inventory: inv.map(|i| Box::new(i.save(owner, info.for_disk))),
        held_entity: ItemId(inv.map_or(0, |i| i.active_item)),
        // `mortarCooldown.LeftFrom(time)` of a never-set cooldown: minus the snapshot time.
        mortar_cooldown: -info.time,
        // Gotcha: set only for disk, but pooled protos reset strings to "" (ResetToPool), so the
        // wire always carries an empty respawnId (out/tap/25675327, every player snapshot).
        respawn_id: Some(String::new()),
        ..Default::default()
    };
    if owner {
        bp.metabolism = Some(Box::new(save_metabolism(p)));
        bp.modifiers = Some(Box::new(PlayerModifiers::default()));
        // A wiped `PlayerState.missions` (EnterGame): no active mission.
        bp.missions = p.missions.then(|| {
            Box::new(Missions {
                active_mission: -1,
                ..Default::default()
            })
        });
    } else {
        bp.player_flags &= !(flags::IS_ADMIN | flags::IS_DEVELOPER);
        if let Some(c) = msg.base_combat.as_mut().filter(|_| !viewer_admin) {
            c.health = 100.0;
            bp.player_flags &= !flags::SPECTATING;
        }
    }
    msg.base_player = Some(Box::new(bp));
}

/// port: BasePlayer.UpdateModelState — alive and visible: the sleeping and crawling bits follow
/// the flags (mounted, ragdoll, relaxed and loading are always off).
#[crate::probe::hit]
fn update_model_state(p: &Player) -> ModelState {
    let mut ms = p.model_state.clone();
    if p.lifestate == super::player::life::DEAD {
        return ms;
    }
    let set = |ms: &mut ModelState, bit: i32, on: bool| {
        if on {
            ms.flags |= bit;
        } else {
            ms.flags &= !bit;
        }
    };
    set(&mut ms, model_flags::SLEEPING, p.has(flags::SLEEPING));
    let crawling = p.has(crate::combat::wounded::WOUNDED)
        && !p.has(crate::combat::wounded::INCAPACITATED);
    set(&mut ms, model_flags::CRAWLING, crawling);
    ms
}

/// port: PlayerMetabolism.Save — M1 has no metabolism sim: fixed start values.
#[crate::probe::hit]
fn save_metabolism(p: &Player) -> PlayerMetabolism {
    PlayerMetabolism {
        health: p.health,
        calories: 100.0,
        hydration: 100.0,
        heartrate: 0.5,
        temperature: 20.0,
        oxygen: 1.0,
        ..Default::default()
    }
}

/// `send_as_snapshot`, ordered.
pub fn send_snapshot(world: &mut World, viewer: Entity, target: Entity) {
    send_as_snapshot(world, viewer, target, true);
}

/// port: BaseNetworkable.SendAsSnapshot(Connection,bool) — `Entities` with the viewer's next
/// ordered counter, or `num` 0xffffffff unordered; a cacheable serialization (`ToStreamForNetwork`)
/// leaves the entity's network cache valid (`net_cache`).
#[crate::probe::hit]
pub fn send_as_snapshot(world: &mut World, viewer: Entity, target: Entity, ordered: bool) {
    let clock = *world.resource::<SimTime>();
    let Some(conn) = world.get::<Subscriber>(viewer).map(|s| s.conn) else {
        return;
    };
    if !should_network_to(world, target, viewer) {
        return;
    }
    let info = SaveInfo {
        for_connection: conn,
        time: clock.seconds(),
        frame: clock.frame,
        for_disk: false,
    };
    let Some(entity) = save(world, target, info) else {
        return;
    };
    if super::net_cache::can_use(world, target, viewer, conn) {
        world.entity_mut(target).insert(super::net_cache::NetCache);
    }
    let Some(mut sub) = world.get_mut::<Subscriber>(viewer) else {
        return;
    };
    let num = if ordered {
        sub.entity_updates = sub.entity_updates.wrapping_add(1);
        sub.entity_updates
    } else {
        rsf_net::UNORDERED
    };
    let msg = Entities { num, entity };
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &msg, SendInfo::RELIABLE);
}
