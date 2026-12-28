//! `throw <itemid> <prefab> [scale]`: wields a thrown weapon (a grenade, a cassette recorder) and
//! sends `ThrownWeapon.DoThrow` from the eyes at the nearest `prefab`.

//! `hurl <itemid> <prefab> <m/s>`: wields a melee weapon and throws it as a projectile at the nearest
//! `prefab` (`BaseMelee.CLProject`); no hit is reported.

use rsf_net::Vector3;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{ProjectileShoot, ProjectileShootProjectile};
use serde_json::json;

use super::agent::Bot;
use super::script_ent::{approach, missing, nearest};
use super::steps::v3;
use crate::error::Result;

pub async fn hurl(bot: &mut Bot, itemid: i32, short: &str, speed: f32) -> Result<()> {
    let Some(t) = nearest(bot, short) else { return missing(bot, "hurl", short) };
    let Some(h) = bot.wield(itemid, 1).await? else { return missing(bot, "hurl", "the item") };
    bot.face(&Vector3 { y: t.pos.y + AIM_UP, ..t.pos.clone() })?;
    bot.idle(1_500).await?;
    let from = super::steps::eye(&bot.view());
    let (dx, dy, dz) = (t.pos.x - from.x, t.pos.y + AIM_UP - from.y, t.pos.z - from.z);
    let k = speed / (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
    let id = 1 + bot.rng.below(1 << 20) as i32;
    let shot = ProjectileShoot {
        ammo_type: itemid,
        projectiles: vec![ProjectileShootProjectile {
            projectile_id: id,
            start_pos: v3(&from),
            start_vel: v3(&Vector3 { x: dx * k, y: dy * k, z: dz * k }),
            seed: bot.rng.below(1 << 30) as i32,
        }],
    };
    let bytes = shot.to_bytes().unwrap_or_default();
    bot.rpc_named(("BaseMelee", "CLProject", 0), h.entity, bytes, json!({"projectile": id, "at": t.id, "speed": speed}), 1500).await.map(drop)
}

/// Aimed this far above the target's origin, so a ground entity is hit rather than the terrain.
const AIM_UP: f32 = 0.3;

pub async fn throw(bot: &mut Bot, itemid: i32, short: &str, scale: f32) -> Result<()> {
    let Some(t) = nearest(bot, short) else { return missing(bot, "throw", short) };
    let Some(h) = bot.wield(itemid, 1).await? else { return missing(bot, "throw", "the item") };
    approach(bot, &t).await?;
    let from = super::steps::eye(&bot.view());
    let (dx, dy, dz) = (t.pos.x - from.x, t.pos.y + AIM_UP - from.y, t.pos.z - from.z);
    let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
    let dir = Vector3 { x: dx / len, y: dy / len, z: dz / len };
    let mut args = Vec::with_capacity(32);
    for f in [from.x, from.y, from.z, dir.x, dir.y, dir.z, scale] {
        args.extend(f.to_le_bytes());
    }
    args.extend(0u32.to_le_bytes());
    let shown = json!({"at": t.id, "eye": [from.x, from.y, from.z], "dir": [dir.x, dir.y, dir.z], "scale": scale});
    bot.rpc_named(("ThrownWeapon", "DoThrow", 0), h.entity, args, shown, 1500).await.map(drop)
}
