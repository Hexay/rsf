//! `BallistaGun` and its subtypes `Cannon` and `Mortar`: mountable siege guns the rider aims.
//! Aim and rotation (`aim`, over the node poses in `pose` and the physics in `checks`), the
//! mount hooks and `CLIENT_ReceiveAimDir` (`hooks`), reload and ammo (`reload`, `ammo`; RPCs in
//! `rpc`), firing (`fire`, the Mortar's in `mortar`), the owner Ballista (`owner`), damage
//! (`damage`), the load (`load`), the `ServerTick` and the save here.
//! Port plan and status: docs/server/BALLISTA-PLAN.md.

pub mod aim;
pub mod ammo;
pub mod body;
pub mod checks;
pub mod clipping;
pub mod collider;
pub mod damage;
pub mod defs;
pub mod fire;
pub mod hooks;
pub mod load;
pub mod mortar;
pub mod owner;
pub mod pose;
pub mod reload;
pub mod rpc;
pub mod tick_pins;
mod vector_fields;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;
use rsf_proto::generated::protobuf::{BallistaGun as ProtoGun, Entity as ProtoEntity, Magazine as ProtoMagazine};

pub use hooks::{can_attempt_mount, on_dismounted, on_mounted, on_parent_changing, player_server_input};
pub use load::post_load;
pub use owner::has_owner;

use crate::building::spawn::PlacedRotation;
use crate::entity::net_cached::with_query;
use crate::entity::{Networkable, Transform};
use crate::math::unity::{self as u, transform};
use crate::rand::UnityRandom;
use crate::sim::SimTime;
use defs::Def;
use pose::Pose;

/// `InvokeRepeating(ServerTick, …, 0.015)`.
const TICK: f32 = 0.015;
/// `InvokeRandomized(SendAimDir, …, 0.2, 0.05)`.
const SEND_AIM: (f32, f32) = (0.2, 0.05);

/// `BaseProjectile.Magazine`'s state on a gun (`ammo_type` 0: none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Magazine {
    pub capacity: i32,
    pub contents: i32,
    pub ammo_type: i32,
}

#[derive(Component, Debug, Clone)]
pub struct Gun {
    pub def: Arc<Def>,
    pub aim_dir: Vec3,
    /// `lastSentAimDir`
    pub last_sent: Vec3,
    pub reload_progress: f32,
    pub magazine: Magazine,
    pub pose: Pose,
    /// The pose at instantiation, which fixes its primitive colliders' scale (`body::place`).
    pub spawn_pose: Pose,
    /// `reloadingPlayer`
    pub reloader: Option<Entity>,
    /// The `ReloadProgress` invoke's next run, while reloading.
    next_reload: Option<f32>,
    /// The post-reload `SendAimDirImmediate(true)` invoke.
    aim_sync_at: Option<f32>,
    /// A lit Cannon fuse: when it burns down, and who lit it.
    fuse: Option<(f32, Entity)>,
    /// `ServerTick`'s next run, and when the last one ran (`timeSinceLastServerTick`).
    next_tick: f32,
    last_tick: f32,
    /// The `SendAimDir` invoke's next run, while mounted.
    next_send_aim: Option<f32>,
    /// The invoke's `Random.Range` jitter. Gotcha: vanilla draws it from the global stream; a
    /// gun-local generator keeps it from shifting every other unpinned draw.
    jitter: UnityRandom,
}

/// port: BallistaGun.ServerInit — `InvokeRepeating(ServerTick, Random.Range(0, 1), 0.015)`;
/// a loading gun's saved state first (`load::load`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(net) = world.get::<Networkable>(e).cloned() else { return };
    let Some(def) = defs::get(world, net.prefab_id) else { return };
    let rot = world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.rotation.into());
    let root = world.get::<PlacedRotation>(e).map_or_else(|| u::euler(rot), |p| p.0);
    let delay = crate::rand::range(world, "BallistaGun.ServerInit", 0.0, 1.0);
    let now = world.resource::<SimTime>().seconds();
    let m = &def.fields.magazine;
    let magazine = Magazine { capacity: m.capacity, contents: m.contents, ammo_type: def.ammo_type };
    let pose = Pose::initial(&def, transform::store(root));
    let mut gun = Gun {
        pose,
        spawn_pose: pose,
        def,
        aim_dir: Vec3::ZERO,
        last_sent: Vec3::ZERO,
        reload_progress: 0.0,
        magazine,
        reloader: None,
        next_reload: None,
        aim_sync_at: None,
        fuse: None,
        next_tick: now + delay,
        last_tick: 0.0,
        next_send_aim: None,
        jitter: UnityRandom::init_state(net.id.0 as i32),
    };
    load::load(world, e, &mut gun);
    world.entity_mut(e).insert(gun);
}

/// Stores the gun's changed state; a turned root moves the entity (`pose::apply_root`), and its
/// node-borne colliders and an enabled rider collider follow the pose.
pub(super) fn commit(world: &mut World, e: Entity, gun: Gun) {
    let before = world.get::<Gun>(e).map(|g| g.pose);
    let pose = gun.pose;
    world.entity_mut(e).insert(gun);
    if before.map(|p| p.root) != Some(pose.root) {
        pose::apply_root(world, e, pose.root);
    }
    if before != Some(pose) {
        body::place(world, e);
    }
    collider::sync(world, e);
}

/// The gun's `ServerTick` invoke, when due now: its dt (`timeSinceLastServerTick`).
fn scheduled_tick(world: &mut World, e: Entity, now: f32) -> Option<f32> {
    let mut gun = world.get_mut::<Gun>(e)?;
    if gun.next_tick > now {
        return None;
    }
    let dt = now - gun.last_tick;
    gun.last_tick = now;
    gun.next_tick = now + TICK - (now - gun.next_tick) % TICK;
    Some(dt)
}

/// port: BallistaGun.ServerTick
#[crate::probe::hit]
fn server_tick(world: &mut World, e: Entity, dt: f32) {
    let Some(mut gun) = world.get::<Gun>(e).cloned() else { return };
    if owner::can_rotate(world, e) {
        aim::rotate_ballista(world, e, &mut gun, dt);
    }
    commit(world, e, gun);
    if !has_owner(world, e)
        && super::mount::mounted_on(world, e).is_some()
        && let Some(gun) = world.get::<Gun>(e)
        && clipping::is_seat_clipping(world, e, gun)
    {
        super::dismount::dismount_all_players(world, e);
    }
}

/// Per frame: the Ballistas' stationary flag (FixedUpdate), then due `ServerTick`s (a replay's
/// pinned ones in place of the schedule: `tick_pins`), `SendAimDir`s, `ReloadProgress`es and the
/// post-reload aim syncs, each in net id order.
pub fn frame(world: &mut World) {
    owner::update_stationary(world);
    let now = world.resource::<SimTime>().seconds();
    for e in guns_where(world, |_| true) {
        let pinned = tick_pins::run_due(world, e);
        if let Some(dt) = scheduled_tick(world, e, now)
            && !pinned
        {
            server_tick(world, e, dt);
        }
    }
    for e in guns_where(world, |g| g.next_send_aim.is_some()) {
        match tick_pins::sends_due(world, e) {
            Some(0) => continue,
            Some(_) => {
                hooks::send_aim_dir(world, e);
                continue;
            }
            None if world.get::<Gun>(e).and_then(|g| g.next_send_aim).is_none_or(|t| t > now) => continue,
            None => {}
        }
        hooks::send_aim_dir(world, e);
        if let Some(mut g) = world.get_mut::<Gun>(e)
            && let Some(at) = g.next_send_aim
        {
            let (repeat, random) = SEND_AIM;
            let jitter = g.jitter.range(-random, random);
            g.next_send_aim = Some(now + repeat - (now - at) % repeat + jitter);
        }
    }
    for e in guns_where(world, |g| g.next_reload.is_some_and(|t| t <= now)) {
        if let Some(mut g) = world.get_mut::<Gun>(e)
            && let Some(at) = g.next_reload
        {
            g.next_reload = Some(now + reload::TICK - (now - at) % reload::TICK);
        }
        reload::reload_progress(world, e);
    }
    for e in guns_where(world, |g| g.aim_sync_at.is_some_and(|t| t <= now)) {
        if let Some(mut g) = world.get_mut::<Gun>(e) {
            g.aim_sync_at = None;
        }
        hooks::send_aim_dir_immediate(world, e, true);
    }
    for e in guns_where(world, |g| g.fuse.is_some_and(|(t, _)| t <= now)) {
        if let Some((_, player)) = world.get_mut::<Gun>(e).and_then(|mut g| g.fuse.take()) {
            fire::fuse_burnt(world, e, player);
        }
    }
}

/// The guns `when` picks, in net id order.
fn guns_where(world: &mut World, when: impl Fn(&Gun) -> bool) -> Vec<Entity> {
    let mut v: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &Gun), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, _, g)| when(g)).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    v.sort_unstable();
    v.into_iter().map(|(_, e)| e).collect()
}

/// port: BallistaGun.Save — `ballistaGun` unless the gun belongs on a vehicle it is not on.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(g) = world.get::<Gun>(e) else { return };
    if g.def.fields.is_mounted_on_vehicle && !has_owner(world, e) {
        msg.ballista_gun = None;
        return;
    }
    let m = g.magazine;
    let loaded = m.ammo_type != 0;
    msg.ballista_gun = Some(Box::new(ProtoGun {
        magazine: Some(Box::new(ProtoMagazine {
            capacity: m.capacity,
            contents: if loaded { m.contents } else { 0 },
            ammo_type: m.ammo_type,
        })),
        reload_progress: g.reload_progress,
        aim_dir: crate::math::Vec3::from(g.aim_dir).proto(),
    }));
}
