//! `BaseLauncher.SV_Launch` (the rocket launcher): a magazine round becomes a `ServerProjectile`
//! entity (the rocket, a `TimedExplosive`) the server flies itself (`weapons::flight`).

use bevy_ecs::prelude::*;
use rsf_net::{NetError, NetReader};
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use super::explosive::Explosive;
use super::flight::Body;
use super::server_projectile;
use crate::building::geom::{euler, look_rotation, mul, rot};
use crate::entity::attack::start_attack_cooldown;
use crate::entity::held::owner_item_lose_condition;
use crate::entity::player::Player;
use crate::entity::rpc::signal_broadcast;
use crate::entity::{NetworkDirty, Networkable, spawn};
use crate::guns::fire::infinite_ammo;
use crate::guns::magazine::{Magazine, ammo_def, modify_ammo_count, weapon_fields};
use crate::guns::reload::{ReloadState, has_reload_cooldown};
use crate::guns::verify::{log, short_name, verify_client_attack};
use crate::physics::Physics;
use crate::rand;
use crate::truth::Prefabs;

/// `BaseLauncher.SV_Launch`.
pub const SV_LAUNCH: u32 = 853_319_324;
/// `BaseEntity.Signal.Attack`.
const SIGNAL_ATTACK: i32 = 0;
pub(super) const SPAWN_MASK: i32 = 1_237_003_025;

/// port: AimConeUtil.GetModifiedAimConeDirection (anywhere inside the cone)
#[crate::probe::hit]
pub fn aim_cone_direction(world: &mut World, cone: f32, dir: PVec3) -> PVec3 {
    let call = crate::probe::call(world, AIM_CONE, |_| crate::probe::Site {
        ent: None,
        user: None,
        v: vec![("aimCone", cone.into()), ("inputVec", dir.into()), ("anywhereInside", true.into())],
    });
    let q = look_rotation(dir, PVec3::UP);
    let cone = cone.max(0.0);
    let (x, y) = rand::inside_unit_circle(world, AIM_CONE);
    let spread = euler(rsf_physics::v3(x * cone * 0.5, y * cone * 0.5, 0.0));
    crate::probe::ret(call, rot(mul(q, spread), rsf_physics::v3(0.0, 0.0, 1.0)))
}

pub(crate) const AIM_CONE: &str = "AimConeUtil.GetModifiedAimConeDirection";
crate::probe::inventory::submit! { crate::probe::Port(AIM_CONE) }

/// port: BaseLauncher.SV_Launch (guard `IsActiveItem`) — args eye position, direction, "use my
/// eyes" bit; a read failure kicks "RPC Error in SV_Launch". The server's aim cone is the
/// prefab's `aimCone` (no mods, burst or stance penalty server-side) plus the ammo's spread.
#[crate::probe::hit]
pub fn sv_launch(world: &mut World, player: Entity, w: Entity, args: &[u8]) -> Result<(), NetError> {
    if !verify_client_attack(world, player, w) {
        world.entity_mut(w).insert(NetworkDirty);
        return Ok(());
    }
    let name = short_name(world, w);
    let reload = world.get::<ReloadState>(w).copied().unwrap_or_default();
    if reload.finished && has_reload_cooldown(world, w) {
        log("ProjectileHack", &format!("Reloading ({name})"));
        return Ok(());
    }
    if let Some(mut r) = world.get_mut::<ReloadState>(w) {
        r.started = false;
        r.finished = false;
    }
    let Some(mag) = world.get::<Magazine>(w).copied() else {
        return Ok(());
    };
    let infinite = infinite_ammo(world, player);
    if !infinite {
        if mag.contents <= 0 {
            log("ProjectileHack", &format!("Launch magazine empty ({name})"));
            return Ok(());
        }
        modify_ammo_count(world, w, -1);
    }
    let source = world.get::<Player>(player).map_or(0, |p| p.userid);
    signal_broadcast(world, w, SIGNAL_ATTACK, "", source);
    let mut r = NetReader::new(args);
    let mut eye = rsf_physics::v3(r.f32()?, r.f32()?, r.f32()?);
    let mut dir = normalized(rsf_physics::v3(r.f32()?, r.f32()?, r.f32()?));
    if r.bool()? {
        eye = crate::entity::bounds::eyes_position(world, player);
        dir = crate::combat::player::body_forward(world, player);
    }
    if !crate::guns::eye::validate_eye_pos(world, player, &name, eye, true) {
        return Ok(());
    }
    let Some(ammo) = ammo_def(world, mag.ammo_type) else {
        log("ProjectileHack", &format!("Item mod not found ({name})"));
        return Ok(());
    };
    let sight = crate::guns::attachments::sight_aim_cone(world, w);
    let cone = weapon_fields(world, w).map_or(0.0, |f| f.get_aim_cone(false, mag.capacity, sight)) + ammo.projectile_spread;
    let pinned = world
        .get_resource_mut::<crate::gather::pins::SpawnPins>()
        .and_then(|mut p| p.take_launch());
    if let Some(r) = pinned {
        dir = rot(euler(rsf_physics::v3(r[0], r[1], r[2])), rsf_physics::v3(0.0, 0.0, 1.0));
    } else if cone > 0.0 {
        dir = aim_cone_direction(world, cone, dir);
    }
    let mut ahead = 1.0;
    let filter = rsf_physics::QueryFilter::mask(SPAWN_MASK);
    if let Some(h) = world.resource::<Physics>().world.raycast(eye, dir, ahead, &filter) {
        ahead = h.distance - 0.1;
    }
    let mult = world
        .get::<Networkable>(w)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.weapon.launcher_speed_multiplier)
        .unwrap_or(1.0);
    let Some(rocket) = launch(world, Some(player), &ammo.projectile_object, eye + dir * ahead, dir, mult) else {
        return Ok(());
    };
    crate::plugins::world_hooks::rocket_launched(world, player, rocket);
    let delay = weapon_fields(world, w).map_or(0.0, |f| f.repeat_delay);
    start_attack_cooldown(world, w, Some(player), delay);
    if !infinite {
        let loss = rand::range(world, "BaseLauncher.SV_Launch", 1.0, 2.0);
        owner_item_lose_condition(world, w, loss);
    }
    Ok(())
}

/// The rocket: created at `at`, `creatorEntity` the shooter, `InitializeVelocity(dir × speed ×
/// mult)` (facing it), spawned (`server_projectile::spawn`).
pub fn launch(world: &mut World, creator: Option<Entity>, path: &str, at: PVec3, dir: PVec3, mult: f32) -> Option<Entity> {
    launch_at(world, creator, path, at, |speed| dir * speed * mult)
}

/// [`launch`] with `velocity` of the projectile's own `speed`.
pub fn launch_at(world: &mut World, creator: Option<Entity>, path: &str, at: PVec3, velocity: impl FnOnce(f32) -> PVec3) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(path)?;
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let e = spawn::create_prefab(world, prefab, at.into(), crate::math::Vec3::ZERO, one)?;
    let speed = Body::new(world, e, PVec3::ZERO)
        .def
        .server_projectile
        .unwrap_or_default()
        .speed;
    let body = server_projectile::initialize_velocity(world, e, velocity(speed));
    world.entity_mut(e).insert((Explosive::new(creator), body));
    server_projectile::spawn(world, e);
    Some(e)
}
