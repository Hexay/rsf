//! Firing: the ballista's client-flown bolt (`SERVER_FireClientProjectile`), a Cannon's fuse
//! (`RequestLightFuse`) and server-flown shot (`Fire`; a Mortar's is in `mortar`), and the state
//! every shot resets (`SERVER_OnProjectileFired`). Status: docs/server/VEHICLES-SIEGE.md § Siege guns.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;
use rsf_physics::Vec3;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::ProjectileShoot;

use super::checks::can_see_fire_point;
use super::reload::{is_loaded, site};
use super::{Gun, hooks, mortar, pose};
use crate::base::flags::{self, RESERVED4, RESERVED5, RESERVED6};
use crate::entity::NetworkDirty;
use crate::entity::attack::{MAX_DESYNC, desync_raw};
use crate::entity::player::{Player, flags as pflags, life};
use crate::entity::rpc::{signal_broadcast, signal_broadcast_no_arg};
use crate::entity::rpc_server::RpcError;
use crate::guns::broadcast::{SIGNAL_ATTACK, mark_hostile_for, projectile_effect};
use crate::guns::eye::{EYE_FORGIVENESS, EYE_PROTECTION};
use crate::guns::fired::{Modifier, Shot, cleanup_expired, has_fired, note_fired};
use crate::guns::magazine::ammo_def;
use crate::guns::verify::{WOUNDED, log, short_name};
use crate::math::unity as u;
use crate::probe::{self, V};
use crate::sim::SimTime;
use crate::truth::ballista_fields::GunKind;
use crate::truth::projectile::AmmoDef;
use crate::vehicle::fire_projectile::fire_projectile;
use crate::vehicle::mount::mounted_on;

/// `FireProjectile`'s `launchOffset` in `Cannon.Fire` and `Mortar.Fire`.
pub(super) const LAUNCH_OFFSET: f32 = 0.25;
/// `Cannon.Fire`'s default `minSpeed`.
const MIN_SPEED: f32 = 100.0;
/// `CanSeeFirePoint`'s radius in the fire checks.
const SIGHT_RADIUS: f32 = 0.05;
/// `BaseEntity.Signal.Deploy` (`Cannon.Signal_LightFuse`).
const SIGNAL_DEPLOY: i32 = 4;

fn kind(world: &World, e: Entity) -> Option<GunKind> {
    world.get::<Gun>(e).map(|g| g.def.fields.kind)
}

/// `FirePoint.position` and `FirePoint.forward`.
pub(super) fn fire_point(world: &World, e: Entity, gun: &Gun) -> Option<(Vec3, Vec3)> {
    let chain = pose::chain(world, e, gun, gun.def.nodes.fire_point?);
    Some((u::transform::world_position(&chain), pose::forward_of(&chain)))
}

/// The SteamID behind `player.Connection` (0 without one).
fn source(world: &World, player: Entity) -> u64 {
    world.get::<Player>(player).filter(|p| p.owner.is_some()).map_or(0, |p| p.userid)
}

/// port: Cannon.Fire — a Ballista has none.
/// port: Mortar.Fire
#[crate::probe::hit]
pub fn fire(world: &mut World, e: Entity, player: Entity) {
    match kind(world, e) {
        Some(GunKind::Cannon) => cannon_fire(world, e, player),
        Some(GunKind::Mortar) => mortar::fire(world, e, player),
        _ => {}
    }
}

/// port: Cannon.Fire — the `AmmoPrefab` shot from the fire point at `minSpeed` 100.
#[crate::probe::hit]
fn cannon_fire(world: &mut World, e: Entity, player: Entity) {
    let Some(gun) = world.get::<Gun>(e).cloned() else { return };
    let fp = fire_point(world, e, &gun);
    let _p = probe::call(world, "Cannon.Fire", |w| {
        site(w, e, Some(player), vec![("minSpeed", MIN_SPEED.into()), ("this.FirePoint.position", fp.map(|f| f.0).into())])
    });
    let prefab = gun.def.fields.ammo_prefab.as_deref().and_then(|p| world.resource::<crate::truth::Prefabs>().id_of(p));
    let (Some((pos, fwd)), Some(prefab)) = (fp, prefab) else { return };
    if fire_projectile(world, e, prefab, pos, fwd, Some(player), LAUNCH_OFFSET, MIN_SPEED).is_some() {
        on_projectile_fired(world, e, player);
    }
}

/// port: BallistaGun.SERVER_OnProjectileFired — the aim synced (`syncAimDirOnFire`), the shooter
/// hostile, the `Attack` signal, the round spent (`Reserved5` off, progress 0). The owner's
/// `RefreshLastUseTime`/`OnFired` (no fire effect on any Ballista) are not modelled; then NPC noise.
#[crate::probe::hit]
pub(super) fn on_projectile_fired(world: &mut World, e: Entity, player: Entity) {
    let _p = probe::call(world, "BallistaGun.SERVER_OnProjectileFired", |w| site(w, e, Some(player), vec![]));
    if world.get::<Gun>(e).is_some_and(|g| g.def.fields.sync_aim_dir_on_fire) {
        hooks::send_aim_dir_immediate(world, e, true);
    }
    mark_hostile_for(world, player);
    let from = source(world, player);
    signal_broadcast(world, e, SIGNAL_ATTACK, "", from);
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.magazine.contents = 0;
        g.reload_progress = 0.0;
    }
    flags::set(world, e, RESERVED5, false);
    crate::animal::brain::noise::weapon_shot(world, player, None);
}

/// port: BallistaGun.CanFire — loaded, not reloading, not waterlogged.
#[crate::probe::port(this = e)]
fn can_fire(world: &World, e: Entity) -> bool {
    is_loaded(world, e) && !flags::has(world, e, RESERVED4) && !super::owner::is_waterlogged(world, e, kind(world, e))
}

/// port: BallistaGun.VerifyClientRPC
#[crate::probe::hit]
fn verify_client_rpc(world: &World, e: Entity, player: Entity) -> bool {
    let p = probe::call(world, "BallistaGun.VerifyClientRPC", |w| site(w, e, Some(player), vec![]));
    let name = short_name(world, e);
    let fail = |why: &str| {
        log("AttackHack", &format!("{why} ({name})"));
        false
    };
    let ok = match (mounted_on(world, e), world.get::<Player>(player)) {
        (None, _) => fail("Owner not found"),
        (Some(m), _) if m != player => fail("Player mismatch"),
        (_, None) => false,
        (_, Some(p)) if p.lifestate == life::DEAD => fail("Player dead"),
        (_, Some(p)) if p.has(WOUNDED) => fail("Player down"),
        (_, Some(p)) if p.has(pflags::SLEEPING) => fail("Player sleeping"),
        _ => match desync_raw(world, player).filter(|&d| d > MAX_DESYNC) {
            Some(d) => {
                log("AttackHack", &format!("Player stalled ({name} with {d}s)"));
                false
            }
            None if world.get::<Gun>(e).is_none_or(|g| g.magazine.ammo_type == 0) => fail("Item not found"),
            None => true,
        },
    };
    probe::ret(p, ok)
}

/// port: BallistaGun.IsFireRPCInvalid + Cannon's (and sight of the fire point) — the loaded
/// ammo's id and projectile mod when the shot may go. `InSafeZone`: no safe zones yet.
#[crate::probe::hit]
fn fire_ammo(world: &mut World, e: Entity, player: Entity) -> Option<(i32, AmmoDef)> {
    if kind(world, e) == Some(GunKind::Ballista) {
        return base_fire_ammo(world, e, player);
    }
    let p = probe::call(world, "Cannon.IsFireRPCInvalid", |w| site(w, e, Some(player), vec![]));
    let r = base_fire_ammo(world, e, player).filter(|_| can_see_fire_point(world, e, player, SIGHT_RADIUS));
    probe::ret(p, r.is_none());
    r
}

fn base_fire_ammo(world: &mut World, e: Entity, player: Entity) -> Option<(i32, AmmoDef)> {
    let p = probe::call(world, "BallistaGun.IsFireRPCInvalid", |w| site(w, e, Some(player), vec![]));
    let r = base_fire_ammo_checks(world, e, player);
    probe::ret(p, r.is_none());
    r
}

fn base_fire_ammo_checks(world: &mut World, e: Entity, player: Entity) -> Option<(i32, AmmoDef)> {
    world.get::<Player>(player)?;
    if !verify_client_rpc(world, e, player) {
        world.entity_mut(e).insert(NetworkDirty);
        return None;
    }
    let m = world.get::<Gun>(e)?.magazine;
    if !is_loaded(world, e) || m.contents != 1 || mounted_on(world, e) != Some(player) || !can_fire(world, e) {
        return None;
    }
    let name = short_name(world, e);
    if m.ammo_type == 0 {
        log("ProjectileHack", &format!("Item not found ({name})"));
        return None;
    }
    let Some(ammo) = ammo_def(world, m.ammo_type) else {
        log("ProjectileHack", &format!("Item mod not found ({name})"));
        return None;
    };
    Some((m.ammo_type, ammo))
}

/// port: BallistaGun.ValidateFirePos at `eye_protection` 4: finite, within `eye_forgiveness` of
/// the muzzle (plus the rider's parent and mount speeds: zero, no ported gun moves), and the
/// muzzle in sight. `eye_penalty` is 0: no violation points.
#[crate::probe::hit]
fn validate_fire_pos(world: &World, e: Entity, player: Entity, pos: Vec3) -> bool {
    let muzzle = world.get::<Gun>(e).and_then(|g| Some(pose::position(world, e, g, g.def.nodes.muzzle?)));
    let p = probe::call(world, "BallistaGun.ValidateFirePos", |w| {
        site(w, e, Some(player), vec![("firePos", pos.into()), ("this.muzzle.position", muzzle.map_or(V::Null, Into::into))])
    });
    let name = short_name(world, e);
    let mut ok = true;
    if !pos.is_finite() {
        log("EyeHack", &format!("Contains NaN ({name})"));
        ok = false;
    }
    if EYE_PROTECTION >= 1 {
        let allowed = EYE_FORGIVENESS;
        let d = muzzle.map_or(f32::INFINITY, |m| u::magnitude(m - pos));
        if d > allowed {
            log("EyeHack", &format!("Distance ({name} on attack with {d}m > {allowed}m)"));
            ok = false;
        }
    }
    if EYE_PROTECTION >= 2 && !can_see_fire_point(world, e, player, SIGHT_RADIUS) {
        log("EyeHack", &format!("Line of sight ({name} on attack) {pos:?}"));
        ok = false;
    }
    probe::ret(p, ok)
}

fn v(p: &rsf_proto::generated::unityengine::Vector3) -> Vec3 {
    rsf_physics::v3(p.x, p.y, p.z)
}

/// port: BallistaGun.SERVER_FireClientProjectile (past its guards) — the rider's one bolt: the
/// fire checks, then the proto (a bad one throws: kick), the eye check against the muzzle,
/// `NoteFiredProjectile` with no weapon, its `Projectile` effect, and the shot's resets.
#[crate::probe::hit]
pub fn fire_client_projectile(world: &mut World, player: Entity, e: Entity, args: &[u8]) -> Result<(), RpcError> {
    let _p = probe::call(world, "BallistaGun.SERVER_FireClientProjectile", |w| site(w, e, None, vec![]));
    let Some((itemid, ammo)) = fire_ammo(world, e, player) else { return Ok(()) };
    let shoot: ProjectileShoot =
        NetReader::new(args).game_proto(Limits::rpc()).map_err(|_| RpcError::InHandler("SERVER_FireClientProjectile"))?;
    if shoot.projectiles.len() != 1 {
        log("ProjectileHack", &format!("Projectile count mismatch ({})", short_name(world, e)));
        return Ok(());
    }
    cleanup_expired(world, player);
    crate::determinism::det_ids::next_guid(world); // projectileGroupId: see determinism::det_ids
    let from = source(world, player);
    for p in &shoot.projectiles {
        if has_fired(world, player, p.projectile_id) {
            log("ProjectileHack", &format!("Duplicate ID ({})", p.projectile_id));
            continue;
        }
        let (start, vel) = (v(&p.start_pos), v(&p.start_vel));
        if !validate_fire_pos(world, e, player, start) {
            continue;
        }
        let shot = Shot {
            id: p.projectile_id,
            start_pos: start,
            start_vel: vel,
            weapon: None,
            velocity_scale: [1.0; 2],
            modifier: Modifier::DEFAULT,
            ammo_itemid: itemid,
            ammo: &ammo,
            position_offset: Vec3::ZERO,
            pickup_item: None,
        };
        note_fired(world, player, shot);
        if has_fired(world, player, p.projectile_id) {
            projectile_effect(world, None, &ammo.projectile_object, start, vel, p.seed, from);
        }
    }
    on_projectile_fired(world, e, player);
    Ok(())
}

/// port: Cannon.RequestLightFuse (past its guards; `Mortar` overrides it with nothing) — a valid
/// shot lights an unlit fuse.
#[crate::probe::hit]
pub fn request_light_fuse(world: &mut World, player: Entity, e: Entity) {
    if kind(world, e) != Some(GunKind::Cannon) {
        return;
    }
    let _p = probe::call(world, "Cannon.RequestLightFuse", |w| site(w, e, None, vec![]));
    if fire_ammo(world, e, player).is_some() && !flags::has(world, e, RESERVED6) {
        light_fuse(world, e, player);
    }
}

/// port: Cannon.LightFuse — the `Deploy` signal, `Reserved6` (fuse lit), the fuse invoke.
#[crate::probe::port(this = e, player = player)]
fn light_fuse(world: &mut World, e: Entity, player: Entity) {
    signal_broadcast_no_arg(world, e, SIGNAL_DEPLOY, 0);
    flags::set(world, e, RESERVED6, true);
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.fuse = Some((now + g.def.fields.fuse_light_time, player));
    }
}

/// `LightFuse`'s invoke: still a valid shot, the Cannon fires and signals `Attack`; the fuse
/// goes out either way.
pub(super) fn fuse_burnt(world: &mut World, e: Entity, player: Entity) {
    if fire_ammo(world, e, player).is_some() {
        fire(world, e, player);
        flags::set(world, e, RESERVED6, false);
        signal_broadcast_no_arg(world, e, SIGNAL_ATTACK, 0);
    } else {
        flags::set(world, e, RESERVED6, false);
    }
}
