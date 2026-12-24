//! The attack heli gunner's turret input (`AttackHelicopterTurret.InputTick`): reload, fire, then
//! the aim — the eye ray clamped to the heli's turret ranges, the gun turned at its bullet hit
//! point, `RPCRotation` past 1°. Node poses: truth components.json `AttackHeliTurretNodes`
//! (prefab space at rest); the gun's muzzle: `turret::aligned_muzzle`.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::{QueryFilter, Quat, Vec3, v3};

use super::turret::{Turret, attached, is_reloading, update_ammo_amounts};
use crate::entity::attack::AttackCooldown;
use crate::guns::magazine::{Magazine, ammo_def, modify_ammo_count, weapon_fields};
use crate::loot::LootInventory;
use crate::math::unity::{self as u, transform::{self, Local}};

/// `GamePhysics.Trace`'s mask in `Ballistics.GetBulletHitPoint`.
const BULLET_MASK: i32 = 1_220_225_809;
const ONE: Vec3 = v3(1.0, 1.0, 1.0);
/// `BaseEntity.Signal.Reload`
const SIGNAL_RELOAD: i32 = 3;

/// The gunner's buttons (`GunnerInputState`); the eye ray is built from `aimAngles`.
pub struct Gunner {
    pub fire1: bool,
    pub reload: bool,
}

fn now(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

fn node(world: &World, e: Entity, name: &str) -> Vec3 {
    let poses = crate::vehicle::prefab(world, e).map(|i| i.components.named_poses.clone()).unwrap_or_default();
    poses.iter().find(|(k, _)| k == name).and_then(|(_, v)| v.first()).map_or(Vec3::ZERO, |p| p.0)
}

fn frame(world: &World, e: Entity) -> Local {
    let (position, rotation) = crate::entity::bounds::world_frame(world, e);
    Local { position, rotation, scale: ONE }
}

/// The turret's node chain: entity, horizontal (yaw), vertical (pitch), socket.
fn chain(world: &World, e: Entity) -> Vec<Local> {
    let (x, y) = world.get::<Turret>(e).map_or((0.0, 0.0), |t| t.rot);
    let (h, v, s) = (node(world, e, "turretHorizontal"), node(world, e, "turretVertical"), node(world, e, "turretSocket"));
    let local = |position, rotation| Local { position, rotation, scale: ONE };
    vec![
        frame(world, e),
        local(h, transform::store(u::euler(v3(0.0, y, 0.0)))),
        local(v - h, transform::store(u::euler(v3(0.0 - x, 0.0, 0.0)))),
        local(s - v, Quat::IDENTITY),
    ]
}

/// The gunner's `eyes.position`: the seat's `eyePositionOverride`.
fn gunner_eyes(world: &World, player: Entity) -> Vec3 {
    let seat = world.get::<crate::vehicle::mount::Mounted>(player).map(|m| m.seat);
    let eye = seat.and_then(|s| crate::vehicle::prefab(world, s)?.components.mount.as_ref()?.eye.map(|e| e.0));
    match (seat, eye) {
        (Some(s), Some(eye)) => {
            let (p, q) = crate::entity::bounds::world_frame(world, s);
            p + q.rotate(eye)
        }
        _ => crate::entity::bounds::eyes_position(world, player),
    }
}

/// port: AttackHelicopterTurret.ClampEyeAngle
#[crate::probe::hit]
fn clamp_eye_angle(heli: &[Local], dir: Vec3, pitch: (f32, f32), yaw: (f32, f32)) -> Vec3 {
    let v = transform::inverse_transform_direction(heli, dir);
    let x = ((f64::from(0.0 - v.y)).asin() as f32 * 57.29578).mono_clamp(pitch.0, pitch.1);
    let y = (f64::from(v.x).atan2(f64::from(v.z)) as f32 * 57.29578).mono_clamp(yaw.0, yaw.1);
    transform::transform_direction(heli, u::rotate(u::euler(v3(x, y, 0.0)), v3(0.0, 0.0, 1.0)))
}

/// port: Ballistics.GetBulletHitPoint(Ray,BaseEntity) — the first hit within 300 m, else 300 m out.
#[crate::probe::hit]
fn bullet_hit_point(world: &World, origin: Vec3, dir: Vec3) -> Vec3 {
    let phys = world.resource::<crate::physics::Physics>();
    phys.world.raycast(origin, dir, 300.0, &QueryFilter::mask(BULLET_MASK)).map_or(origin + dir * 300.0, |h| h.point)
}

/// port: AttackHelicopterTurret.InputTick (the gunner view is the caller's check) — whether a
/// shot was fired.
#[crate::probe::hit]
pub fn input_tick(world: &mut World, heli: Entity, e: Entity, player: Entity, g: &Gunner) -> bool {
    let mut fired = false;
    if g.reload {
        if let Some(w) = attached(world, e) {
            try_reload(world, e, w);
        }
    } else if g.fire1 {
        fired = try_fire_weapon(world, e);
    } else if let Some(w) = attached(world, e) {
        crate::autoturret::spin::warmup_tick(world, w, false);
    }
    let aim = world.get::<crate::entity::player::Player>(player).map_or(crate::math::Vec3::ZERO, |p| p.aim_angles);
    let dir = u::rotate(u::euler(v3(aim.x, aim.y, aim.z)), v3(0.0, 0.0, 1.0));
    let origin = gunner_eyes(world, player) + dir * 0.5;
    let f = crate::vehicle::prefab(world, heli).and_then(|i| i.fields.attack.clone()).unwrap_or_default();
    let heli_chain = [frame(world, heli)];
    let dir = clamp_eye_angle(&heli_chain, dir, f.turret_pitch, f.turret_yaw);
    let mut hit = bullet_hit_point(world, origin, dir);
    hit.y -= world.get::<Turret>(e).map_or(0.0, |t| t.muzzle.y);
    let socket = transform::world_position(&chain(world, e));
    let local = transform::inverse_transform_direction(&[frame(world, e)], hit - socket);
    let euler = u::euler_angles(u::look_rotation(local, v3(0.0, 1.0, 0.0)));
    let (x, y) = (0.0 - euler.x, euler.y);
    let Some(mut t) = world.get_mut::<Turret>(e) else { return fired };
    t.rot = (x, y);
    if (x - t.last_sent.0).abs() > 1.0 || (y - t.last_sent.1).abs() > 1.0 {
        t.last_sent = (x, y);
        let mut args = now(world).to_le_bytes().to_vec();
        args.extend(x.to_le_bytes());
        args.extend(y.to_le_bytes());
        super::net::group_rpc(world, e, "RPCRotation", args);
    }
    fired
}

/// `GunXAngle` / `GunYAngle`: the nodes' `localEulerAngles` as stored.
pub fn gun_angles(world: &World, e: Entity) -> (f32, f32) {
    let (x, y) = world.get::<Turret>(e).map_or((0.0, 0.0), |t| t.rot);
    let gx = u::euler_angles(transform::store(u::euler(v3(0.0 - x, 0.0, 0.0)))).x;
    let gy = u::euler_angles(transform::store(u::euler(v3(0.0, y, 0.0)))).y;
    (gx, gy)
}

/// port: AttackHelicopterTurret.TryFireWeapon — an empty clip reloads instead; past the gun's
/// cooldown `ServerUse` from the socket along the vertical node, `UpdateAmmoAmounts`, `RPCAmmo`.
#[crate::probe::hit]
fn try_fire_weapon(world: &mut World, e: Entity) -> bool {
    let Some(w) = attached(world, e) else { return false };
    if let Some(m) = world.get::<Magazine>(w).copied() {
        if m.contents <= 0 {
            try_reload(world, e, w);
            return false;
        }
        if world.get::<AttackCooldown>(w).is_some_and(|c| c.next_attack_time > now(world)) {
            return false;
        }
        crate::autoturret::spin::warmup_tick(world, w, true);
        if !crate::autoturret::spin::can_shoot(world, w) {
            return false;
        }
    }
    let mut c = chain(world, e);
    let muzzle = world.get::<Turret>(e).map_or(Vec3::ZERO, |t| t.muzzle);
    c.push(Local { position: muzzle, rotation: Quat::IDENTITY, scale: ONE });
    let (from, fwd) = (transform::world_position(&c), u::rotate(transform::world_rotation(&c), v3(0.0, 0.0, 1.0)));
    let pose = crate::entity::held_port::UsePose { muzzle: Some((from, fwd)), ..Default::default() };
    crate::entity::held_port::server_use_with(world, w, &crate::entity::held_port::UseParams::DEFAULT, pose);
    update_ammo_amounts(world, e);
    let t = world.get::<Turret>(e).cloned().unwrap_or_default();
    let mut args = (t.clip as i16).to_le_bytes().to_vec();
    args.extend((t.inv as i16).to_le_bytes());
    super::net::group_rpc(world, e, "RPCAmmo", args);
    true
}

/// port: AttackHelicopterTurret.TryReload → BaseProjectile.ServerTryReload(turret inventory): not
/// while reloading; `TryReload` from the turret's stacks (the magazine's type, else with ammo
/// switching another of its types, the clip refunded), `DoRemoves`, the reload signal,
/// `lastReloadTime`, `StartAttackCooldown(reloadTime)`; then `UpdateAmmoAmounts`.
#[crate::probe::hit]
fn try_reload(world: &mut World, e: Entity, w: Entity) -> bool {
    if is_reloading(world, e, w) {
        return false;
    }
    let (Some(f), Some(m)) = (weapon_fields(world, w), world.get::<Magazine>(w).copied()) else { return false };
    let stacks = |world: &World, id: i32| -> Vec<u64> { world.get::<LootInventory>(e).map(|c| c.0.items.iter().filter(|i| i.itemid == id).map(|i| i.uid).collect()).unwrap_or_default() };
    let mut uids = stacks(world, m.ammo_type);
    if uids.is_empty() {
        let other = world.get::<LootInventory>(e).and_then(|c| c.0.items.iter().find(|i| ammo_def(world, i.itemid).is_some_and(|a| a.is_ammo(m.ammo_types))).map(|i| i.itemid));
        let Some(other) = other.filter(|_| f.magazine.allow_ammo_switching) else { return false };
        uids = stacks(world, other);
        if m.contents > 0 {
            refund(world, e, m.ammo_type, m.contents);
            crate::guns::magazine::set_ammo_count(world, w, 0);
        }
        if let Some(mut mag) = world.get_mut::<Magazine>(w) {
            mag.ammo_type = other;
        }
    }
    let mut need = world.get::<Magazine>(w).map_or(0, |m| m.capacity - m.contents);
    for uid in uids {
        let Some(have) = world.get::<LootInventory>(e).map(|c| c.0.find(uid).map(|i| c.0.items[i].amount)) else { break };
        let Some(have) = have else { continue };
        let n = need.min(have);
        let used = crate::plugins::item_hooks::item_use_in(world, e, uid, n);
        let Some(mut c) = world.get_mut::<LootInventory>(e) else { break };
        let Some(i) = c.0.find(uid) else { continue };
        if crate::item::take::use_item(&mut c.0.items[i], used) {
            crate::item::removes::queue_loot(world, e, uid);
        }
        if let Some(mut c) = world.get_mut::<LootInventory>(e) {
            c.0.dirty = true;
        }
        modify_ammo_count(world, w, n);
        need -= n;
        if need <= 0 {
            break;
        }
    }
    world.entity_mut(w).insert(crate::entity::NetworkDirty);
    crate::item::removes::do_removes(world);
    if f.send_reload_signal_from_server {
        crate::guns::broadcast::signal_broadcast_with_fallback(world, w, SIGNAL_RELOAD, 0, None, 0.0);
    }
    let t = now(world);
    if let Some(mut x) = world.get_mut::<Turret>(e) {
        x.reload_at = Some(t);
    }
    let (next, delta) = (world.get::<AttackCooldown>(w).copied().unwrap_or_default().next_attack_time, world.resource::<crate::sim::SimTime>().slack_delta());
    let next_attack_time = crate::entity::attack::calculate_cooldown_time(next, f.reload_time, t, 0.1, delta);
    world.entity_mut(w).insert(AttackCooldown { next_attack_time });
    update_ammo_amounts(world, e);
    true
}

/// The clip's rounds back into the turret (`refund` before an ammo switch).
fn refund(world: &mut World, e: Entity, itemid: i32, n: i32) {
    if let Some(item) = crate::item_create::create(world, itemid, n)
        && let Some(mut c) = world.entity_mut(e).take::<LootInventory>()
    {
        let _ = crate::loot::move_to(world, &mut c.0, item);
        world.entity_mut(e).insert(c);
    }
}
