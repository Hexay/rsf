//! AutoTurret's host side of rsf-io's `turret`: its effects, the interference neighbours, the
//! authorized list and RPCs, save/load. Targeting and firing: `autoturret`; NPC sentries are
//! `clocks::sentry`.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_proto::generated::protobuf::{AutoTurret as ProtoTurret, Entity as ProtoEntity};
use rsf_proto::generated::unityengine::Vector3;

use super::{IoState, with_io};
use crate::deployable::ctx;
use crate::entity::Transform;

/// `Sentry.interferenceradius`.
const INTERFERENCE_RADIUS: f32 = 40.0;

/// `authorizedPlayers` (a HashSet; insertion order here).
#[derive(Component, Debug, Clone, Default)]
pub struct TurretAuth(pub Vec<u64>);

fn entity(world: &World, id: u64) -> Option<Entity> {
    world.get_resource::<IoState>()?.ents.get(&id).copied()
}

/// An `Effect.server.Run` rsf-io asked for, by the prefab field naming it: the sounds play on the
/// turret, `SetTarget`'s two at its position.
pub fn run_effect(world: &mut World, id: u64, field: &str) {
    let Some(e) = entity(world, id).filter(|&e| world.get_entity(e).is_ok()) else { return };
    // Gotcha: rsf-io's graph runs without the world, so these fire after the change: not cancellable.
    let hook = match field {
        "onlineSound" => Some(rsf_plugins::Hook::OnTurretStartup),
        "offlineSound" => Some(rsf_plugins::Hook::OnTurretShutdown),
        _ => None,
    };
    if let Some(hook) = hook {
        crate::plugins::event_hooks::one(world, hook, e);
    }
    let Some(path) = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(field)?.as_str().map(str::to_owned)) else { return };
    let zero = rsf_physics::v3(0.0, 0.0, 0.0);
    if matches!(field, "targetLostEffect" | "targetAcquiredEffect" | "detectUpEffectPrefab" | "detectDownEffectPrefab") {
        let pos = world.get::<Transform>(e).map_or(zero, |t| t.position.into());
        crate::combat::effects::run_at(world, &path, pos, rsf_physics::v3(0.0, 1.0, 0.0), 0);
    } else {
        crate::combat::effects::run_on(world, &path, e, 0, zero, zero, 0, 0);
    }
}

/// port: AutoTurret.ServerInit_Interference — no `AddNearbyTurrets` while a save loads
/// (`PostServerLoad_Interference` runs it then).
#[crate::probe::hit(vector = super::turret_vector::server_init_interference)]
pub fn server_init_interference(world: &mut World, id: u64) {
    if !world.contains_resource::<crate::stability::LoadingSave>() {
        add_nearby_turrets(world, id);
    }
}

/// port: AutoTurret.AddNearbyTurrets — the turret nodes within the interference radius, by
/// position (spawned deployables have no colliders for `Vis.Entities`), in net id order.
#[crate::probe::hit]
pub fn add_nearby_turrets(world: &mut World, id: u64) {
    let pos = |t: &Transform| -> rsf_physics::Vec3 { t.position.into() };
    let Some(at) = entity(world, id).and_then(|e| world.get::<Transform>(e)).map(pos) else { return };
    let found: Vec<u64> = {
        let s = world.resource::<IoState>();
        s.io.nodes
            .values()
            .filter(|n| matches!(n.kind, Kind::AutoTurret(_)) && !n.destroyed)
            .filter_map(|n| Some((n.id, pos(world.get::<Transform>(*s.ents.get(&n.id)?)?))))
            .filter(|(_, p)| (*p - at).length() <= INTERFERENCE_RADIUS)
            .map(|(n, _)| n)
            .collect()
    };
    with_io(world, |io| rsf_io::turret::add_nearby_turrets(io, id, &found));
}

/// `rsf_deploy::turrets::auto::post_server_load`'s engine on a loaded player turret.
struct PostLoad<'w> {
    world: &'w mut World,
    e: Entity,
    /// The IO base chain (`IOEntity.PostServerLoad`): io::spawn's per-node pass.
    base: fn(&mut World, u64),
}

impl rsf_deploy::env::Env for PostLoad<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        crate::farming::entity_of(self.world, player).is_some_and(|p| crate::privilege::lookup::can_build(self.world, p))
    }
}

impl rsf_deploy::turrets::auto::AutoTurretEnv for PostLoad<'_> {
    fn send_network_update(&mut self, _turret: u64) {
        self.world.entity_mut(self.e).insert(crate::entity::NetworkDirty);
    }

    fn base_post_server_load(&mut self, turret: u64) {
        (self.base)(self.world, turret);
    }

    fn reload(&mut self, _turret: u64) {
        crate::autoturret::weapon::reload_loaded(self.world, self.e);
    }

    fn post_server_load_interference(&mut self, turret: u64) {
        add_nearby_turrets(self.world, turret);
    }
}

/// `AutoTurret.PostServerLoad` of the player turret on node `id` (a disk load; `base` = the IO
/// base chain). `ShouldApplyInterference`: true (an IO node is never an `NPCAutoTurret`).
pub fn post_server_load(world: &mut World, id: u64, base: fn(&mut World, u64)) {
    let Some(e) = entity(world, id) else { return base(world, id) };
    let mut dirty = false;
    rsf_deploy::turrets::auto::post_server_load(&mut PostLoad { world, e, base }, id, &mut dirty, true);
    crate::autoturret::weapon::set_total_ammo_dirty(world, e, dirty);
}

/// port: AutoTurret.IsAuthed(UInt64)
#[crate::probe::hit]
pub fn is_authed(world: &World, e: Entity, id: u64) -> bool {
    world.get::<TurretAuth>(e).is_some_and(|a| rsf_deploy::turrets::auto::is_authed(&a.0, id))
}

/// port: AutoTurret.Load (+ Load_Interference) — the authorized list, `PowerOrder` (raising
/// `GlobalPowerCounter`: rsf-io's on first power-up), the interfering turrets; the aim is
/// `clocks::turret`'s.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, t: &mut rsf_io::kind::Turret) {
    let saved = world.get::<crate::persist::load::SavedRecord>(e).and_then(|r| r.0.autoturret.as_deref()).cloned();
    let users = saved.as_ref().map_or_else(Vec::new, |a| a.users.iter().map(|u| u.userid).collect());
    if let Some(a) = &saved {
        t.power_order = a.power_order;
        t.interfering = a.interference_list.iter().map(|n| n.0).collect();
        let mut s = world.get_resource_or_init::<IoState>();
        s.io.world.turret_power_counter = s.io.world.turret_power_counter.max(a.power_order);
    }
    world.entity_mut(e).insert(TurretAuth(users));
}

/// port: AutoTurret.Save — `aimDir` (`Vector3.forward` until a sweep moves it: `clocks::save`
/// writes that), the authorized list to disk and to authed viewers, `powerOrder` to disk.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut ProtoEntity) {
    crate::entity::save_chain::base(world, e, info, msg, "AutoTurret");
    let fresh = || Box::new(ProtoTurret { aim_dir: Vector3 { x: 0.0, y: 0.0, z: 1.0 }, ..Default::default() });
    if let Some(b) = crate::autoturret::brain(world, e) {
        msg.autoturret.get_or_insert_with(fresh).aim_dir = Vector3 { x: b.aim_dir.x, y: b.aim_dir.y, z: b.aim_dir.z };
    }
    // rcEntity on disk only, a pooled message; the identifier is the loaded record's (no RC rename is ported)
    if !info.for_disk {
        msg.rc_entity = None;
    } else if crate::deployable::ctx::is(world, e, "AutoTurret") {
        let identifier = msg.rc_entity.as_ref().and_then(|r| r.identifier.clone()).unwrap_or_default();
        msg.rc_entity = Some(Box::new(crate::entity::msg_pool::pooled_rc_entity(world, Some(identifier))));
    }
    let Some(a) = world.get::<TurretAuth>(e) else { return };
    let t = msg.autoturret.get_or_insert_with(fresh);
    let uid = crate::base::viewer_userid(world, info.for_connection);
    t.users = if info.for_disk || a.0.contains(&uid) {
        crate::entity::msg_pool::pooled_name_ids(world, a.0.iter().copied())
    } else {
        Vec::new()
    };
    if info.for_disk
        && let Some(id) = super::node_id(world, e)
        && let Some(Kind::AutoTurret(k)) = world.get_resource::<IoState>().and_then(|s| s.io.nodes.get(&id)).map(|n| &n.kind)
    {
        let valid = |n: u64| crate::entity::is_valid(world, entity(world, n));
        let s = rsf_deploy::turrets::auto::save_interference(k.power_order, &k.interfering, valid);
        t.power_order = s.power_order;
        t.interference_list = s.interference_list.into_iter().map(rsf_proto::generated::global::NetworkableId).collect();
    }
}

crate::probe::inventory::submit! { crate::entity::save_chain::SaveLink { class: "AutoTurret", run: save } }
