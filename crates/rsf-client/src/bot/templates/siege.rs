//! Siege guns (`BallistaGun`, `Cannon`, `Mortar`): spawn one, mount, aim with the mouse, switch
//! ammo, reload (sometimes cancelled), fire as that gun fires, the admin commands, dismount.

use rsf_net::Vector3;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{ProjectileShoot, ProjectileShootProjectile};
use serde_json::json;

use crate::bot::agent::Bot;
use crate::bot::precond;
use crate::bot::steps::{eye, v3};
use crate::error::Result;

const SWITCH_AMMO: u32 = 4_118_009_042;
const RELOAD_START: u32 = 2_817_383_917;
const CANCEL_RELOAD: u32 = 1_188_838_966;
const FIRE_CLIENT_PROJECTILE: u32 = 296_086_248;
const LIGHT_FUSE: u32 = 2_658_947_749;
/// Hammerhead bolt speed (items.json `projectile`), m/s.
const BOLT_SPEED: f32 = 80.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ballista,
    Cannon,
    Mortar,
}

struct Gun {
    kind: Kind,
    prefab: u32,
    ammo: i32,
    reload_ms: u64,
}

const GUNS: [Gun; 3] = [
    Gun { kind: Kind::Ballista, prefab: 1_853_547_378, ammo: -19_318_653, reload_ms: 4_000 },
    Gun { kind: Kind::Cannon, prefab: 4_179_234_465, ammo: -411_735_114, reload_ms: 3_000 },
    Gun { kind: Kind::Mortar, prefab: 3_181_101_008, ammo: 963_150_711, reload_ms: 2_667 },
];

pub async fn siege(bot: &mut Bot) -> Result<()> {
    let gun = &GUNS[bot.rng.below(GUNS.len())];
    bot.ensure_item(gun.ammo, 5).await?;
    let at = bot.ground_ahead(3.0);
    let Some(ent) = bot.spawn_entity(gun.prefab, &at).await? else {
        return super::skipped(bot, "siege", "spawn failed");
    };
    let Some(seat) = precond::mount(bot, &ent).await? else {
        bot.kill_entity(ent.id).await?;
        return super::skipped(bot, "siege", "mount refused");
    };
    let switch = ("BallistaGun", "SERVER_SwitchAmmoTo", SWITCH_AMMO);
    bot.rpc_named(switch, seat, gun.ammo.to_le_bytes().to_vec(), json!([gun.ammo]), 400).await?;
    aim(bot).await?;
    let start = ("BallistaGun", "SERVER_ReloadStart", RELOAD_START);
    bot.rpc_named(start, seat, Vec::new(), json!([]), 300).await?;
    if bot.rng.below(4) == 0 {
        bot.idle(gun.reload_ms / 3).await?;
        bot.rpc_named(("BallistaGun", "SERVER_CancelReload", CANCEL_RELOAD), seat, Vec::new(), json!([]), 300).await?;
        bot.rpc_named(start, seat, Vec::new(), json!([]), 300).await?;
    }
    // A mortar fires itself when its reload completes (Mortar.LoadAmmo).
    bot.idle(gun.reload_ms + 600).await?;
    match gun.kind {
        Kind::Ballista => fire_bolt(bot, seat, gun.ammo).await?,
        Kind::Cannon => {
            bot.rpc_named(("Cannon", "RequestLightFuse", LIGHT_FUSE), seat, Vec::new(), json!([]), 1_600).await?;
        }
        Kind::Mortar => {}
    }
    let admin = if gun.kind == Kind::Ballista { "ballistagun.reload 1" } else { "cannon.adminfire" };
    bot.intent("console", admin.split(' ').next().unwrap_or(admin), json!(admin), 0, 1_200, |c| c.console(admin))
        .await?;
    precond::dismount(bot).await?;
    bot.kill_entity(ent.id).await?;
    Ok(())
}

/// Drags the mouse for a moment: `PlayerServerInput` turns `mouseDelta` into aim while mounted.
async fn aim(bot: &mut Bot) -> Result<()> {
    let d = Vector3 { x: bot.rng.range_f32(-20.0, 20.0), y: bot.rng.range_f32(-10.0, 10.0), z: 0.0 };
    set_mouse(bot, d)?;
    bot.idle(600).await?;
    set_mouse(bot, Vector3::default())
}

fn set_mouse(bot: &mut Bot, d: Vector3) -> Result<()> {
    if let Some(m) = bot.client()?.mover_mut() {
        m.mouse_delta = d;
    }
    Ok(())
}

/// `SERVER_FireClientProjectile` from in front of the eyes along the look direction (the muzzle
/// check may reject it: the bot has no gun node poses).
async fn fire_bolt(bot: &mut Bot, seat: u64, ammo: i32) -> Result<()> {
    let from = eye(&bot.view());
    let f = bot.client()?.mover_mut().map(|m| m.look()).unwrap_or(Vector3 { x: 0.0, y: 0.0, z: 1.0 });
    let start = Vector3 { x: from.x + f.x, y: from.y + f.y, z: from.z + f.z };
    let vel = Vector3 { x: f.x * BOLT_SPEED, y: f.y * BOLT_SPEED, z: f.z * BOLT_SPEED };
    let id = 1 + bot.rng.below(1 << 20) as i32;
    let shot = ProjectileShoot {
        ammo_type: ammo,
        projectiles: vec![ProjectileShootProjectile {
            projectile_id: id,
            start_pos: v3(&start),
            start_vel: v3(&vel),
            seed: bot.rng.below(1 << 30) as i32,
        }],
    };
    let bytes = shot.to_bytes().unwrap_or_default();
    bot.rpc_named(("BallistaGun", "SERVER_FireClientProjectile", FIRE_CLIENT_PROJECTILE), seat, bytes, json!({"projectile": id}), 600)
        .await?;
    Ok(())
}
