//! Combat templates: melee swings and a revolver shot at a nearby target.

use rsf_net::Vector3;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Attack, PlayerAttack, PlayerProjectileAttack, ProjectileShoot, ProjectileShootProjectile};
use serde_json::{Value, json};

use crate::bot::agent::Bot;
use crate::bot::args::{Ctx, melee_attack};
use crate::bot::observe::Outcome;
use crate::bot::steps::{eye, item, v3};
use crate::attack::{MeleeHit, player_attack};
use crate::bot::truth::Bounds;
use crate::bot::view::{NEARBY, Near, View};
use crate::error::Result;

const CL_PROJECT: u32 = 3_168_282_921;
const ON_PROJECTILE_ATTACK: u32 = 363_681_694;
const START_RELOAD: u32 = 555_589_155;
const RELOAD: u32 = 1_720_368_164;
/// `ammo.pistol` and its muzzle speed, m/s.
const PISTOL: (i32, f32) = (item::PISTOL_AMMO, 300.0);

/// An awake other player if one is near, else a damageable world entity.
pub fn pick_target(bot: &mut Bot) -> Option<Near> {
    let v = bot.view();
    let players: Vec<Near> = v
        .other_players()
        .filter(|p| p.player.is_some_and(|(_, f)| f & 0x10 == 0) && p.dist < NEARBY)
        .cloned()
        .collect();
    if let Some(p) = bot.rng.pick(&players) {
        return Some(p.clone());
    }
    // Close ones only: the walk there is the template's main cost (2.5 m/s).
    let things: Vec<Near> = v
        .near
        .iter()
        .filter(|n| n.parent == 0 && n.player.is_none() && n.dist < 12.0 && bot.sh.truth.is(n.prefab, "BaseCombatEntity"))
        .take(6)
        .cloned()
        .collect();
    bot.rng.pick(&things).cloned()
}

/// The nearest world entity a swing can hit (damageable or a resource: trees, ores).
pub fn nearest_hittable(bot: &Bot, v: &View) -> Option<Near> {
    let t = &bot.sh.truth;
    v.near
        .iter()
        .find(|n| {
            n.parent == 0 && n.dist < 20.0 && (t.is(n.prefab, "BaseCombatEntity") || t.is(n.prefab, "ResourceEntity"))
        })
        .cloned()
}

/// One melee swing of the active item at `target` (FIRE_PRIMARY + `PlayerAttack`): at its bounds'
/// centre with the hit point on their surface when the truth has them (MeleeHack measures the
/// hit point to the bounds and overlaps the collider there), else 1 m above its origin.
pub async fn swing_at(bot: &mut Bot, held: u64, target: &Near) -> Result<Outcome> {
    swing_at_point(bot, held, target, &Aim::default()).await
}

/// Where [`swing_at_point`] hits: the bounds' centre when `inside` (a collider well inside its
/// bounds, the tesla coil, which a surface point misses), or `local` (a point in the target's
/// yaw-rotated space); a non-zero `bone` (StringPool id) replaces the attack's hit bone.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aim {
    pub inside: bool,
    pub bone: u32,
    pub local: Option<[f32; 3]>,
}

/// [`swing_at`] aimed as `how` says.
pub async fn swing_at_point(bot: &mut Bot, held: u64, target: &Near, how: &Aim) -> Result<Outcome> {
    let pose = bot.client()?.cache.get(target.id).cloned();
    let bounds = bot.sh.truth.bounds.get(&target.prefab).filter(|_| target.player.is_none()).cloned();
    let yaw = pose.as_ref().map_or(0.0, |p| p.rot.y);
    let inside = how.inside || how.local.is_some();
    let aim = match (how.local, bounds.as_ref()) {
        (Some([x, y, z]), _) => rotate_yaw(&target.pos, yaw, &Vector3 { x, y, z }),
        (None, Some(b)) => rotate_yaw(&target.pos, yaw, &Vector3 { x: b.center.x, y: b.center.y, z: b.center.z }),
        (None, None) => Vector3 { y: target.pos.y + 1.0, ..target.pos.clone() },
    };
    bot.face(&aim)?;
    let v = bot.view();
    let cx = Ctx { view: &v, target: None, aim: Some(target), aim_pose: pose.as_ref() };
    let hit = bounds.and_then(|b| if inside { Some(aim.clone()) } else { surface_hit(&eye(&v), &aim, yaw, &b) }).map(|end| {
        let from = eye(&v);
        let d = normalize(&Vector3 { x: aim.x - from.x, y: aim.y - from.y, z: aim.z - from.z });
        MeleeHit { target: target.id, start: from, end, normal: Vector3 { x: -d.x, y: -d.y, z: -d.z }, material: 0 }
    });
    let Some(mut pa) = hit.map(|h| player_attack(&h, pose.as_ref())).or_else(|| melee_attack(&cx)) else {
        return Ok(Outcome::failed("no hit"));
    };
    if let Some(a) = pa.attack.as_mut().filter(|_| how.bone != 0) {
        a.hit_bone = how.bone;
    }
    bot.intent("rpc", "BaseMelee.PlayerAttack", json!({"hit": target.id}), held, 900, |c| {
        c.attack_with(held, &pa)
    })
    .await
}

pub async fn melee(bot: &mut Bot) -> Result<()> {
    let Some(h) = bot.wield(item::HATCHET, 1).await? else {
        return Ok(());
    };
    let Some(t) = pick_target(bot) else {
        bot.note("template", "melee", json!("no target"), &Outcome::failed("no target"));
        return Ok(());
    };
    bot.go_to(&t.pos, 1.6).await?;
    for _ in 0..3 {
        swing_at(bot, h.entity, &t).await?;
    }
    Ok(())
}

pub async fn shoot(bot: &mut Bot) -> Result<()> {
    bot.ensure_item(item::PISTOL_AMMO, 30).await?;
    let Some(h) = bot.wield(item::REVOLVER, 1).await? else {
        return Ok(());
    };
    let Some(t) = pick_target(bot) else {
        bot.note("template", "shoot", json!("no target"), &Outcome::failed("no target"));
        return bot.holster().await;
    };
    if t.dist > 12.0 {
        bot.go_to(&t.pos, 8.0).await?;
    }
    fire_at(bot, h.entity, &t, PISTOL, 0).await?;
    reload(bot, h.entity).await?;
    bot.holster().await
}

/// Live Gen2 animals the client knows (any distance), nearest first.
fn animals(bot: &mut Bot) -> Result<Vec<Near>> {
    let me = bot.view().pos;
    let sh = bot.sh.clone();
    let t = &sh.truth;
    let mut out: Vec<Near> = bot
        .client()?
        .cache
        .iter()
        .filter(|e| e.parent == 0 && t.is(e.prefab_id, "BaseNPC2"))
        .map(|e| {
            let d = ((e.pos.x - me.x).powi(2) + (e.pos.y - me.y).powi(2) + (e.pos.z - me.z).powi(2)).sqrt();
            Near { id: e.id, prefab: e.prefab_id, pos: e.pos.clone(), flags: e.flags, dist: d, parent: 0, player: None }
        })
        .collect();
    out.sort_by(|a, b| a.dist.total_cmp(&b.dist));
    Ok(out)
}

/// `template hunt` (scripts only): the revolver at the nearest stag, boar, polar bear or bear (else
/// any Gen2 animal), from within 20 m (a bear's charge kills the bot at melee range), until it is
/// gone (dead) or 32 shots; a reload first (the kit's revolver comes empty) and every magazine.
pub async fn hunt(bot: &mut Bot) -> Result<()> {
    const MAGAZINE: u32 = 8;
    bot.ensure_item(item::PISTOL_AMMO, 64).await?;
    let Some(h) = bot.wield(item::REVOLVER, 1).await? else {
        return Ok(());
    };
    let all = animals(bot)?;
    let t = &bot.sh.truth;
    // Least dangerous first: a bear's charge kills the bot before 8 revolver hits kill it.
    let pick = ["Stag", "Boar", "PolarBear", "Bear"].iter().find_map(|c| all.iter().find(|n| t.is(n.prefab, c)));
    let Some(id) = pick.or(all.first()).map(|n| n.id) else {
        bot.note("template", "hunt", json!("no animal"), &Outcome::failed("no animal"));
        return bot.holster().await;
    };
    reload(bot, h.entity).await?;
    for shot in 1..=32 {
        let Some(n) = animals(bot)?.into_iter().find(|n| n.id == id) else { break };
        if n.dist > 20.0 {
            bot.go_to(&n.pos, 15.0).await?;
        }
        fire_at(bot, h.entity, &n, PISTOL, 0).await?;
        if shot % MAGAZINE == 0 {
            reload(bot, h.entity).await?;
        }
    }
    bot.holster().await
}

/// One shot of `ammo` (item, muzzle speed) at `t` (`CLProject`) and its reported hit (`OnProjectileAttack`).
pub async fn fire_at(bot: &mut Bot, held: u64, t: &Near, (ammo_type, speed): (i32, f32), hit_bone: u32) -> Result<()> {
    let aim = Vector3 { y: t.pos.y + 1.0, ..t.pos.clone() };
    bot.face(&aim)?;
    let from = eye(&bot.view());
    let d = Vector3 { x: aim.x - from.x, y: aim.y - from.y, z: aim.z - from.z };
    let dist = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt().max(0.1);
    let dir = Vector3 { x: d.x / dist, y: d.y / dist, z: d.z / dist };
    let vel = Vector3 { x: dir.x * speed, y: dir.y * speed, z: dir.z * speed };
    let id = 1 + bot.rng.below(1 << 20) as i32;
    let shot = ProjectileShoot {
        ammo_type,
        projectiles: vec![ProjectileShootProjectile {
            projectile_id: id,
            start_pos: v3(&from),
            start_vel: v3(&vel),
            seed: bot.rng.below(1 << 30) as i32,
        }],
    };
    let bytes = shot.to_bytes().unwrap_or_default();
    bot.rpc_named(("BaseProjectile", "CLProject", CL_PROJECT), held, bytes, json!({"projectile": id, "target": t.id}), 200)
        .await?;
    let hit = Vector3 { x: aim.x - dir.x * 0.2, y: aim.y - dir.y * 0.2, z: aim.z - dir.z * 0.2 };
    let attack = PlayerProjectileAttack {
        player_attack: Some(Box::new(PlayerAttack {
            attack: Some(Box::new(Attack {
                point_start: v3(&from),
                point_end: v3(&hit),
                hit_id: NetworkableId(t.id),
                hit_bone,
                hit_position_world: v3(&hit),
                hit_normal_world: v3(&Vector3 { x: -dir.x, y: -dir.y, z: -dir.z }),
                ..Default::default()
            })),
            projectile_id: id,
        })),
        hit_velocity: v3(&vel),
        hit_distance: dist,
        travel_time: dist / speed,
    };
    let own = bot.view().own_id;
    let bytes = attack.to_bytes().unwrap_or_default();
    bot.rpc_named(("BasePlayer", "OnProjectileAttack", ON_PROJECTILE_ATTACK), own, bytes, json!({"projectile": id, "hit": t.id}), 800)
        .await?;
    Ok(())
}

fn normalize(v: &Vector3) -> Vector3 {
    let l = (v.x * v.x + v.y * v.y + v.z * v.z).sqrt().max(1e-6);
    Vector3 { x: v.x / l, y: v.y / l, z: v.z / l }
}

/// `origin + Quaternion.Euler(0, yaw, 0) * v`; `inverse` applies the opposite turn.
fn yawed(origin: &Vector3, yaw: f32, v: &Vector3, inverse: bool) -> Vector3 {
    let (s, c) = yaw.to_radians().sin_cos();
    let s = if inverse { -s } else { s };
    Vector3 { x: origin.x + v.x * c + v.z * s, y: origin.y + v.y, z: origin.z - v.x * s + v.z * c }
}

fn rotate_yaw(origin: &Vector3, yaw: f32, v: &Vector3) -> Vector3 {
    yawed(origin, yaw, v, false)
}

/// Where the ray from `from` to the bounds' centre `at` enters them (upright, turned by `yaw`);
/// `None` from inside.
fn surface_hit(from: &Vector3, at: &Vector3, yaw: f32, b: &Bounds) -> Option<Vector3> {
    let zero = Vector3 { x: 0.0, y: 0.0, z: 0.0 };
    let d = normalize(&Vector3 { x: at.x - from.x, y: at.y - from.y, z: at.z - from.z });
    let o = yawed(&zero, yaw, &Vector3 { x: from.x - at.x, y: from.y - at.y, z: from.z - at.z }, true);
    let ld = yawed(&zero, yaw, &d, true);
    let mut t = f32::NEG_INFINITY;
    for (o, d, e) in [(o.x, ld.x, b.extents.x), (o.y, ld.y, b.extents.y), (o.z, ld.z, b.extents.z)] {
        if d.abs() > 1e-6 {
            t = t.max(((-e - o) / d).min((e - o) / d));
        }
    }
    (t > 0.0).then_some(Vector3 { x: from.x + d.x * t, y: from.y + d.y * t, z: from.z + d.z * t })
}

async fn reload(bot: &mut Bot, held: u64) -> Result<()> {
    // Reload is refused while its cooldown (the revolver's reloadTime 3.4 s) has > 1 s left; an
    // RPC's settle time ends early on the server's answer, so the wait is explicit.
    bot.rpc_named(("BaseProjectile", "StartReload", START_RELOAD), held, Vec::new(), Value::Null, 300)
        .await?;
    bot.idle(2600).await?;
    bot.rpc_named(("BaseProjectile", "Reload", RELOAD), held, Vec::new(), Value::Null, 600)
        .await?;
    Ok(())
}
