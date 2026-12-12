//! Mirrors the entity cache into Bevy: create on `Entities`, move on `EntityPosition` and on
//! snapshot updates, despawn on `EntityDestroy` and on leaving a network group. Entities whose
//! prefab doesn't resolve (or players, which are skinned and not drawn yet) get a marker. Every
//! pose goes through `lerp::PoseUpdates`, interpolated where vanilla would (`lerp::rule`).
//! Server position corrections addressed to us are queued for the local player (`player::sync`).

use super::agents::{NetFlags, queue_montage};
use super::lerp::position::LerpParams;
use super::lerp::rule::{self, LerpClass, player_lerps};
use super::lerp::{PoseUpdate, PoseUpdates};
use super::markers::Markers;
use super::players::OwnPlayer;
use crate::anim::montage::PendingMontages;
use crate::assets::AssetDb;
use crate::convert;
use crate::physics::{EntityColliders, Physics};
use crate::spawn::{PendingPrefab, RootPose};
use bevy::prelude::*;
use crossbeam_channel::Receiver;
use rsf_client::rpc::ServerRpc;
use rsf_client::world::player_flags::RECEIVING_SNAPSHOT;
use rsf_client::{CachedEntity, EntityCache, PlayerState};
use rsf_net::{Packet, Vector3};
use std::collections::{BTreeMap, HashMap};

/// Packets applied per frame; a capture's join snapshot is a few thousand.
const PACKETS_PER_FRAME: usize = 5000;

#[derive(Resource)]
pub struct EntityFeed {
    rx: Receiver<Packet>,
    pub cache: EntityCache,
    spawned: HashMap<u64, (Entity, u32)>,
    pub own: Option<u64>,
    pub camera_placed: bool,
    /// Frames in a row without a packet.
    pub quiet_frames: u32,
    /// Prefab ids with no catalog prefab, with entity counts.
    pub unresolved: BTreeMap<u32, usize>,
    pub packets: u64,
    /// `ForcePositionTo*` positions not yet applied by the local player, oldest first.
    pub corrections: Vec<Vector3>,
    /// Every correction seen (rsf-client counts the same ones).
    pub correction_count: u64,
    /// Updates of our own networked position.
    pub own_updates: u64,
    /// The latest `ForceViewAnglesTo` forward vector not yet applied by the local player.
    pub forced_view: Option<Vector3>,
    /// EnvSync's latest `environment.dateTime` (`DateTime.ToBinary`).
    pub env_date: Option<i64>,
    /// EnvSync's latest `environment.engineTime` (seconds; the clouds' scroll clock).
    pub env_engine_time: Option<f32>,
    /// EnvSync messages received: each one re-sets the clock, even with an unchanged date.
    pub env_syncs: u64,
    /// Latest value of every server `ConsoleReplicatedVars` entry (`weather.*` drives the sky).
    pub convars: HashMap<String, String>,
    /// Our inventory and loot session.
    pub state: PlayerState,
    /// Per prefab id, read from its root BaseEntity script once.
    lerp_classes: HashMap<u32, LerpClass>,
}

impl EntityFeed {
    pub fn new(rx: Receiver<Packet>) -> Self {
        Self {
            rx,
            cache: EntityCache::new(0),
            spawned: HashMap::new(),
            own: None,
            camera_placed: false,
            quiet_frames: 0,
            unresolved: BTreeMap::new(),
            packets: 0,
            corrections: Vec::new(),
            correction_count: 0,
            own_updates: 0,
            forced_view: None,
            env_date: None,
            env_engine_time: None,
            env_syncs: 0,
            convars: HashMap::new(),
            state: PlayerState::default(),
            lerp_classes: HashMap::new(),
        }
    }

    /// The lerp parameters when vanilla interpolates `ce`'s current pose, else None.
    fn lerp_of(&mut self, db: &AssetDb, ce: &CachedEntity) -> Option<LerpParams> {
        if ce.player.is_some() {
            return player_lerps(ce, self.own == Some(ce.id)).then_some(rule::PLAYER);
        }
        let class = *self.lerp_classes.entry(ce.prefab_id).or_insert_with(|| {
            db.catalog
                .pool_path(ce.prefab_id)
                .map_or(LerpClass::NONE, |p| LerpClass::read(db, &p))
        });
        class.lerps(ce.parent_bone).then_some(class.params)
    }

    pub fn own_entity(&self) -> Option<&CachedEntity> {
        self.own.and_then(|id| self.cache.get(id))
    }

    pub fn spawned_count(&self) -> usize {
        self.spawned.len()
    }
}

pub fn place(pos: &Vector3, rot: &Vector3) -> Transform {
    Transform {
        translation: Vec3::from_array(convert::position([pos.x, pos.y, pos.z])),
        rotation: convert::euler_degrees([rot.x, rot.y, rot.z]),
        scale: Vec3::ONE,
    }
}

/// Ids a packet may change; `None` for a group change, which can drop many.
fn touched(p: &Packet) -> Option<Vec<u64>> {
    Some(match p {
        Packet::Entities(e) => e
            .entity
            .base_networkable
            .as_deref()
            .map(|n| vec![n.uid.0])
            .unwrap_or_default(),
        Packet::EntityPosition(m) => vec![m.id],
        Packet::EntityDestroy(m) => vec![m.id],
        Packet::GroupLeave(_) | Packet::GroupDestroy(_) => return None,
        _ => Vec::new(),
    })
}

/// The bits of a frame's systems `sync_entity` needs.
struct Ctx<'a, 'w, 's> {
    commands: Commands<'w, 's>,
    db: &'a AssetDb,
    markers: &'a Markers,
    physics: Option<(&'a Physics, &'a mut EntityColliders)>,
    poses: &'a mut PoseUpdates,
    now: f32,
}

#[expect(clippy::too_many_arguments, reason = "Bevy system")]
pub fn apply_entity_packets(
    commands: Commands,
    mut feed: ResMut<EntityFeed>,
    db: Res<AssetDb>,
    markers: Option<Res<Markers>>,
    physics: Option<Res<Physics>>,
    mut colliders: Option<ResMut<EntityColliders>>,
    time: Res<Time<Real>>,
    mut montages: ResMut<PendingMontages>,
    mut poses: ResMut<PoseUpdates>,
) {
    let Some(markers) = markers else { return };
    let mut ctx = Ctx {
        commands,
        db: &db,
        markers: &markers,
        physics: physics.as_deref().zip(colliders.as_deref_mut()),
        poses: &mut poses,
        now: time.elapsed_secs(),
    };
    feed.quiet_frames += 1;
    for _ in 0..PACKETS_PER_FRAME {
        let Ok(p) = feed.rx.try_recv() else { break };
        if matches!(p, Packet::Tick(_)) {
            continue;
        }
        feed.quiet_frames = 0;
        feed.packets += 1;
        note_server_state(&mut feed, &p);
        queue_montage(&p, |id| feed.spawned.get(&id).map(|s| s.0), &mut montages, ctx.now);
        let ids = touched(&p);
        feed.cache.apply(&p);
        let ids = ids.unwrap_or_else(|| {
            feed.spawned
                .keys()
                .filter(|id| feed.cache.get(**id).is_none())
                .copied()
                .collect()
        });
        for id in ids {
            sync_entity(&mut ctx, &mut feed, id);
        }
        apply_own_state(&mut feed, &p);
    }
}

/// After `sync_entity`, so the first own snapshot (which names us) already counts as ours.
fn apply_own_state(feed: &mut EntityFeed, p: &Packet) {
    let f = &mut *feed;
    let own = f.own.and_then(|id| f.cache.get(id));
    let userid = own.and_then(|o| o.player.as_ref()).map_or(0, |p| p.userid);
    f.state.apply(own, userid, p);
}

/// Records server position/view corrections, the EnvSync clock and replicated convars.
fn note_server_state(feed: &mut EntityFeed, p: &Packet) {
    match p {
        Packet::RpcMessage(m) => match ServerRpc::parse(m) {
            Ok(ServerRpc::ForcePosition { pos, .. }) => {
                info!("server correction to {pos:?}");
                feed.correction_count += 1;
                feed.corrections.push(pos);
            }
            Ok(ServerRpc::ForceViewAnglesTo(f)) => feed.forced_view = Some(f),
            _ => {}
        },
        Packet::Entities(e) => {
            if let Some(env) = e.entity.environment.as_deref() {
                feed.env_date = Some(env.date_time);
                feed.env_engine_time = Some(env.engine_time);
                feed.env_syncs += 1;
            }
        }
        Packet::ConsoleReplicatedVars(v) => feed.convars.extend(v.0.iter().cloned()),
        _ => {}
    }
}

fn sync_entity(ctx: &mut Ctx, feed: &mut EntityFeed, id: u64) {
    let ce = feed.cache.get(id).cloned();
    if let Some((phys, colliders)) = ctx.physics.as_mut() {
        colliders.replace_entity_colliders(phys, id, ce.as_ref());
    }
    let Some(ce) = ce else {
        if let Some((e, _)) = feed.spawned.remove(&id) {
            ctx.commands.entity(e).despawn();
        }
        return;
    };
    if feed.own.is_none()
        && ce
            .player
            .as_ref()
            .is_some_and(|p| p.flags & RECEIVING_SNAPSHOT != 0)
    {
        info!("own player {id} at {:?}", ce.pos);
        feed.own = Some(id);
    }
    if feed.own == Some(id) {
        feed.own_updates += 1;
    }
    let to = place(&ce.pos, &ce.rot);
    let lerp = feed.lerp_of(ctx.db, &ce);
    let e = match feed.spawned.get(&id).copied() {
        Some((e, prefab)) if prefab == ce.prefab_id => {
            // Through commands: an entity spawned earlier this frame isn't in the world yet.
            if ce.player.is_none() {
                ctx.commands.entity(e).insert(NetFlags(ce.flags));
            }
            e
        }
        old => {
            if let Some((e, _)) = old {
                ctx.commands.entity(e).despawn();
            }
            let e = spawn_entity(ctx, feed, &ce, to);
            feed.spawned.insert(id, (e, ce.prefab_id));
            e
        }
    };
    ctx.poses.0.push(PoseUpdate {
        entity: e,
        to,
        server_time: ce.time,
        lerp,
    });
}

fn spawn_entity(ctx: &mut Ctx, feed: &mut EntityFeed, ce: &CachedEntity, t: Transform) -> Entity {
    let mut e = ctx.commands.spawn((t, Visibility::default()));
    if let Some((parent, _)) = feed.spawned.get(&ce.parent) {
        e.insert(ChildOf(*parent));
    }
    let path = ctx
        .db
        .catalog
        .pool_path(ce.prefab_id)
        .filter(|p| ctx.db.catalog.find(p).is_some());
    match (&ce.player, path) {
        (Some(_), _) => {
            e.with_child((
                Mesh3d(ctx.markers.capsule.clone()),
                MeshMaterial3d(ctx.markers.player.clone()),
                Transform::from_xyz(0.0, super::markers::CAPSULE_CENTRE, 0.0),
            ));
            if feed.own == Some(ce.id) {
                e.insert((OwnPlayer, Visibility::Hidden));
            }
        }
        (None, Some(path)) => {
            debug!("entity {} {path} at {:?}", ce.id, ce.pos);
            e.insert((
                NetFlags(ce.flags),
                PendingPrefab {
                    path,
                    chain: Vec::new(),
                    root: RootPose::KeepScale,
                },
            ));
        }
        (None, None) => {
            *feed.unresolved.entry(ce.prefab_id).or_default() += 1;
            e.with_child((
                Mesh3d(ctx.markers.cube.clone()),
                MeshMaterial3d(ctx.markers.unknown.clone()),
            ));
        }
    }
    e.id()
}
