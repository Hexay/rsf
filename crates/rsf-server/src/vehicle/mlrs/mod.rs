//! `MLRS` (docs/server/VEHICLES.md § MLRS): the target walked by the mounted player's keys, the
//! launcher realigning towards it (`aim`), firing its rocket tubes (`fire`). The rotators are
//! modelled as their stored local rotations under the entity's Transform.

pub mod aim;
pub mod colliders;
pub mod fire;
pub mod rpc;
pub mod save;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use crate::base::flags;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::math::mathf;
use crate::math::unity as u;

/// `MLRS.FLAG_FIRING_ROCKETS`, `FLAG_HAS_AIMING_MODULE`.
pub const FIRING: i32 = flags::RESERVED6;
pub const HAS_MODULE: i32 = flags::RESERVED8;
/// port: MLRS.get_HasAimingModule
#[crate::probe::hit]
pub fn has_aiming_module(world: &World, e: Entity) -> bool {
    flags::has(world, e, HAS_MODULE)
}

/// port: MLRS.get_IsFiringRockets
#[crate::probe::hit]
pub fn is_firing_rockets(world: &World, e: Entity) -> bool {
    flags::has(world, e, FIRING)
}

/// `MLRS.CanBeUsed`.
pub fn can_be_used(world: &World, e: Entity) -> bool {
    rsf_vehicle::air_misc_port::mlrs_can_be_used(flags::get(world, e))
}

/// `MLRS.brokenDownMinutes`.
const BROKEN_DOWN_MINUTES: f32 = 20.0;
const FIXED_DT: f32 = 0.0625;

/// Prefab data: truth `MlrsFields`, the `MLRSNodes` locals and the rocket's projectile.
#[derive(Debug, Clone, Default)]
pub struct Def {
    pub h_pos: Vec3,
    pub v_pos: Vec3,
    pub fire_pos: Vec3,
    pub fire_rot: Quat,
    pub h_rot_speed: f32,
    pub v_rot_speed: f32,
    pub v_rot_max: f32,
    pub min_range: f32,
    pub target_area_radius: f32,
    pub tubes: Vec<Vec3>,
    pub rocket_speed: f32,
    /// `-gravity.y × gravityModifier`.
    pub rocket_base_gravity: f32,
    pub damage_radius: f32,
}

#[derive(Component, Debug, Clone)]
pub struct Mlrs {
    pub def: Def,
    pub user_target: Vec3,
    pub true_target: Vec3,
    pub true_hit: Vec3,
    pub h_local: Quat,
    pub v_local: Quat,
    pub gravity_mult: f32,
    pub ammo: i32,
    pub realigning: bool,
    pub initial_load: bool,
    pub up_down: f32,
    pub left_right: f32,
    pub next_rocket: i32,
    pub radius_mod: i32,
    pub owner: Option<Entity>,
    /// `timeSinceBroken` as the invoke clock's time it read 0.
    pub broken_at: f32,
    pub last_sent: (Vec3, Vec3),
    /// The rocket and dashboard storages' net ids (`*StorageInstance.uid`).
    pub storage_ids: (u64, u64),
}

fn node(info: &crate::truth::PrefabInfo, name: &str) -> Option<(Vec3, Quat)> {
    let key = format!("{name}.local");
    info.components.named_poses.iter().find(|(k, _)| *k == key).and_then(|(_, v)| v.first().copied())
}

fn def_of(world: &World, info: &crate::truth::PrefabInfo) -> Option<Def> {
    let f = info.fields.vehicle.as_ref()?.mlrs.clone()?;
    let (h_pos, _) = node(info, "hRotator")?;
    let (v_pos, _) = node(info, "vRotator")?;
    let (fire_pos, fire_rot) = node(info, "firingPoint")?;
    let rocket = world.resource::<crate::truth::Prefabs>().id_of(&f.rocket)?;
    let sp = world.get_resource::<crate::combat::data::CombatData>()?.explosives.get(&rocket)?.server_projectile?;
    let radius = world.resource::<crate::truth::Prefabs>().get(rocket).and_then(|r| r.fields.weapon.explosive.as_ref()).map_or(0.0, |x| x.explosion_radius);
    Some(Def {
        h_pos,
        v_pos,
        fire_pos,
        fire_rot,
        h_rot_speed: f.h_rot_speed,
        v_rot_speed: f.v_rot_speed,
        v_rot_max: f.v_rot_max,
        min_range: f.min_range,
        target_area_radius: f.target_area_radius,
        tubes: f.tubes,
        rocket_speed: sp.speed,
        rocket_base_gravity: (-f64::from(aim::GRAVITY_Y) * f64::from(sp.gravity_modifier)) as f32,
        damage_radius: radius,
    })
}

/// port: MLRS.InitShared (rocket speed, gravity, damage radius) and the rotators' prefab pose;
/// `UserTargetHitPos` starts at zero, `isInitialLoad` true.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(info) = crate::vehicle::prefab(world, e).filter(|i| i.is("MLRS")).cloned() else { return };
    if !world.contains_resource::<crate::combat::data::CombatData>() {
        return; // a restored one: init_restored
    }
    let Some(def) = def_of(world, &info) else {
        tracing::warn!("MLRS {}: no truth MLRSNodes / rocket projectile (stage components.json)", info.path);
        return;
    };
    let h_local = node(&info, "hRotator").map_or(Quat::IDENTITY, |n| n.1);
    let v_local = node(&info, "vRotator").map_or(Quat::IDENTITY, |n| n.1);
    let mut m = Mlrs {
        def,
        user_target: Vec3::ZERO,
        true_target: Vec3::ZERO,
        true_hit: Vec3::ZERO,
        h_local,
        v_local,
        gravity_mult: 0.0,
        ammo: 0,
        realigning: false,
        initial_load: true,
        up_down: 0.0,
        left_right: 0.0,
        next_rocket: 0,
        radius_mod: 0,
        owner: None,
        broken_at: 0.0,
        last_sent: (Vec3::ZERO, Vec3::ZERO),
        storage_ids: (0, 0),
    };
    save::load(world, e, &mut m);
    colliders::place(world, e, &m);
    world.entity_mut(e).insert(m);
}

/// `server_init` for the save's MLRSs: `Sim::new` restores them before the combat data (their
/// rocket's projectile) is installed.
pub fn init_restored(world: &mut World) {
    let todo: Vec<Entity> = world
        .query_filtered::<Entity, (With<crate::entity::saved::Restored>, Without<Mlrs>)>()
        .iter(world)
        .collect();
    for e in todo {
        server_init(world, e);
    }
}

/// port: MLRS.PlayerServerInput — FORWARD/BACKWARD → ±1 up/down, LEFT/RIGHT → ∓1/±1 left/right.
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, seat: Entity) {
    let Some(held) = world.get::<crate::entity::player::Player>(player).map(|p| p.buttons.0) else { return };
    let Some(mut m) = world.get_mut::<Mlrs>(seat) else { return };
    use crate::entity::player::buttons as b;
    let down = |x: i32| held & x != 0;
    m.up_down = if down(b::FORWARD) { 1.0 } else if down(b::BACKWARD) { -1.0 } else { 0.0 };
    m.left_right = if down(b::LEFT) { -1.0 } else if down(b::RIGHT) { 1.0 } else { 0.0 };
}

/// The MLRSs' `VehicleFixedUpdate` per fixed step (`clocks::fixed`), in net id order, descending.
pub fn fixed_update(world: &mut World) {
    link_storages(world);
    // Off the grid only the rotators turn (no sends): their colliders block placements.
    let quiet = crate::determinism::start::off_fixed_grid(world);    crate::clocks::fixed::each_step(world, |world, time| {
        let mut due: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &Mlrs), (), _>(world, |q, w| q.iter(w).map(|(e, n, _)| (n.id.0, e)).collect());
        due.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
        for (_, e) in due {
            if quiet {
                quiet_realign(world, e);
            } else {
                vehicle_fixed_update(world, e, time);
            }
        }
    });
}

fn quiet_realign(world: &mut World, e: Entity) {
    let Some(mut m) = world.get::<Mlrs>(e).cloned() else { return };
    if flags::has(world, e, flags::BROKEN) || is_firing_rockets(world, e) {
        return;
    }
    realign(world, e, &mut m, false);
    world.entity_mut(e).insert(m);
}

/// port: MLRS.OnChildAdded — the storages' ids once spawned (a fresh MLRS's children follow its
/// ServerInit), saved by `Save` whether or not a fixed step ran.
#[crate::probe::hit]
fn link_storages(world: &mut World) {
    let todo: Vec<Entity> = with_query::<(Entity, &Networkable, &Mlrs), (), _>(world, |q, w| q.iter(w).filter(|(.., m)| m.storage_ids == (0, 0)).map(|(e, ..)| e).collect());
    for e in todo {
        let ids = fire::storage_ids(world, e);
        if let Some(mut m) = world.get_mut::<Mlrs>(e) {
            m.storage_ids = ids;
        }
    }
}

/// port: MLRS.VehicleFixedUpdate — broken: only the module flag until 20 minutes pass; else the
/// storages' state, the target walked by the input while usable and mounted, and (not firing) the
/// realignment towards `trueTargetHitPos` with its new physics hit position.
#[crate::probe::hit]
fn vehicle_fixed_update(world: &mut World, e: Entity, now: f32) {
    let Some(mut m) = world.get::<Mlrs>(e).cloned() else { return };
    if flags::has(world, e, flags::BROKEN) {
        if now - m.broken_at < BROKEN_DOWN_MINUTES * 60.0 {
            let module = fire::aiming_module(world, e).is_some();
            flags::set(world, e, HAS_MODULE, module);
            return;
        }
        flags::set(world, e, flags::BROKEN, false);
    }
    let ammo_before = m.ammo;
    if !fire::update_storage_state(world, e, &mut m) {
        return;
    }
    if can_be_used(world, e) && crate::vehicle::mount::mounted_on(world, e).is_some() {
        let w = |a: f32| f64::from(a);
        let fwd = (w(m.up_down) * 75.0 * w(FIXED_DT)) as f32;
        let right = (w(m.left_right) * 75.0 * w(FIXED_DT)) as f32;
        let mut p = m.user_target;
        p.z = (w(p.z) + w(fwd)) as f32;
        p.x = (w(p.x) + w(right)) as f32;
        aim::set_user_target_hit_pos(world, &mut m, p);
    }
    if !is_firing_rockets(world, e) {
        realign(world, e, &mut m, true);
    }
    let changed = !u::eq_v(m.user_target, m.last_sent.0) || !u::eq_v(m.true_hit, m.last_sent.1) || m.ammo != ammo_before;
    if changed {
        m.last_sent = (m.user_target, m.true_hit);
        world.entity_mut(e).insert(crate::entity::NetworkDirty);
    }
    world.entity_mut(e).insert(m);
}

/// `hit`: recompute `trueHitPos` (its casts; off the grid nothing sends it).
fn realign(world: &World, e: Entity, m: &mut Mlrs, hit: bool) {
    let (h, v, g) = aim::hit_pos_to_rotation(world, e, m, m.true_target);
    let mult = (f64::from(g) / -f64::from(aim::GRAVITY_Y)) as f32;
    let off = |a: f32, b: f32| mathf::delta_angle(a, b).abs() > 0.001;
    m.realigning = off(aim::v_rotation(m), v) || off(aim::h_rotation(world, e, m), h) || !mathf::approximately(m.gravity_mult, mult);
    if !m.realigning {
        return;
    }
    if m.initial_load {
        aim::set_v_rotation(m, v);
        aim::set_h_rotation(world, e, m, h);
        m.initial_load = false;
    } else {
        let to_v = move_towards_angle(aim::v_rotation(m), v, (f64::from(FIXED_DT) * f64::from(m.def.v_rot_speed)) as f32);
        aim::set_v_rotation(m, to_v);
        let to_h = move_towards_angle(aim::h_rotation(world, e, m), h, (f64::from(FIXED_DT) * f64::from(m.def.h_rot_speed)) as f32);
        aim::set_h_rotation(world, e, m, to_h);
    }
    m.gravity_mult = mult;
    colliders::place(world, e, m);
    if !hit {
        return;
    }
    let (pos, fwd, _) = aim::firing_point(world, e, m);
    let id = world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    let gravity = (f64::from(aim::GRAVITY_Y) * f64::from(m.gravity_mult)) as f32;
    m.true_hit = aim::physics_hit_pos(world, id, pos, fwd, m.def.rocket_speed, gravity);
}

/// port: Mathf.MoveTowardsAngle
#[crate::probe::hit]
fn move_towards_angle(current: f32, target: f32, max_delta: f32) -> f32 {
    let d = mathf::delta_angle(current, target);
    if -max_delta < d && d < max_delta {
        return target;
    }
    mathf::move_towards(current, (f64::from(current) + f64::from(d)) as f32, max_delta)
}

/// The tap's dump fields after `MLRS <flags> <health> m=`.
pub fn dump_fields(world: &World, e: Entity) -> Option<String> {
    let m = world.get::<Mlrs>(e)?;
    let b = |f: f32| format!("0x{:08x}", f.to_bits());
    let v = |p: Vec3| format!("{}:{}:{}", b(p.x), b(p.y), b(p.z));
    let realign = if m.realigning { "True" } else { "False" };
    Some(format!(
        "{}:{}:{}:{}:{}:{}:{realign}:{}:{}",
        v(m.user_target),
        v(m.true_hit),
        b(aim::h_rotation(world, e, m)),
        b(aim::v_rotation(m)),
        b(m.gravity_mult),
        m.ammo,
        m.next_rocket,
        m.radius_mod
    ))
}
