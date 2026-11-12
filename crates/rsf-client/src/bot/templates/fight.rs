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
use crate::bot::view::{NEARBY, Near, View};
use crate::error::Result;

const CL_PROJECT: u32 = 3_168_282_921;
const ON_PROJECTILE_ATTACK: u32 = 363_681_694;
const START_RELOAD: u32 = 555_589_155;
const RELOAD: u32 = 1_720_368_164;
/// `ammo.pistol`'s muzzle speed, m/s.
const PISTOL_SPEED: f32 = 300.0;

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

/// One melee swing of the active item at `target` (FIRE_PRIMARY + `PlayerAttack`).
pub async fn swing_at(bot: &mut Bot, held: u64, target: &Near) -> Result<Outcome> {
    bot.face(&Vector3 { y: target.pos.y + 1.0, ..target.pos.clone() })?;
    let v = bot.view();
    let pose = bot.client()?.cache.get(target.id).cloned();
    let cx = Ctx { view: &v, target: None, aim: Some(target), aim_pose: pose.as_ref() };
    let Some(pa) = melee_attack(&cx) else {
        return Ok(Outcome::failed("no hit"));
    };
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
    fire_at(bot, h.entity, &t).await?;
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
        fire_at(bot, h.entity, &n).await?;
        if shot % MAGAZINE == 0 {
            reload(bot, h.entity).await?;
        }
    }
    bot.holster().await
}

/// One revolver shot at `t` (`CLProject`) and its reported hit (`OnProjectileAttack`).
async fn fire_at(bot: &mut Bot, held: u64, t: &Near) -> Result<()> {
    let aim = Vector3 { y: t.pos.y + 1.0, ..t.pos.clone() };
    bot.face(&aim)?;
    let from = eye(&bot.view());
    let d = Vector3 { x: aim.x - from.x, y: aim.y - from.y, z: aim.z - from.z };
    let dist = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt().max(0.1);
    let dir = Vector3 { x: d.x / dist, y: d.y / dist, z: d.z / dist };
    let vel = Vector3 { x: dir.x * PISTOL_SPEED, y: dir.y * PISTOL_SPEED, z: dir.z * PISTOL_SPEED };
    let id = 1 + bot.rng.below(1 << 20) as i32;
    let shot = ProjectileShoot {
        ammo_type: item::PISTOL_AMMO,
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
                hit_position_world: v3(&hit),
                hit_normal_world: v3(&Vector3 { x: -dir.x, y: -dir.y, z: -dir.z }),
                ..Default::default()
            })),
            projectile_id: id,
        })),
        hit_velocity: v3(&vel),
        hit_distance: dist,
        travel_time: dist / PISTOL_SPEED,
    };
    let own = bot.view().own_id;
    let bytes = attack.to_bytes().unwrap_or_default();
    bot.rpc_named(("BasePlayer", "OnProjectileAttack", ON_PROJECTILE_ATTACK), own, bytes, json!({"projectile": id, "hit": t.id}), 800)
        .await?;
    Ok(())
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
