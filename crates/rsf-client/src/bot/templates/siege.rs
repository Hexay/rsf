//! Siege guns (`BallistaGun`, `Mortar`): deploy one, mount, aim with the mouse, switch
//! ammo, reload (sometimes cancelled), fire as that gun fires, the admin commands, dismount.

use rsf_net::Vector3;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{ProjectileShoot, ProjectileShootProjectile};
use rsf_proto::generated::unityengine::Vector3 as PVec3;
use serde_json::json;

use crate::bot::agent::Bot;
use crate::bot::precond;
use crate::bot::steps::{eye, item, prefab, v3};
use crate::bot::view::Near;
use crate::error::Result;

const SWITCH_AMMO: u32 = 4_118_009_042;
const RELOAD_START: u32 = 2_817_383_917;
const CANCEL_RELOAD: u32 = 1_188_838_966;
const FIRE_CLIENT_PROJECTILE: u32 = 296_086_248;
/// Hammerhead bolt speed (items.json `projectile`), m/s.
const BOLT_SPEED: f32 = 80.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ballista,
    Mortar,
}

struct Gun {
    kind: Kind,
    item: i32,
    prefab: u32,
    ammo: i32,
    reload_ms: u64,
}

// TODO: the cannon (item -34_498_533, cannon.deployed 2_936_999_800, cannonball -411_735_114,
// 3 s reload) deploys only onto a construction: needs a foundation step first.
const GUNS: [Gun; 2] = [
    Gun { kind: Kind::Ballista, item: 1_714_509_152, prefab: 1_853_547_378, ammo: -19_318_653, reload_ms: 4_000 },
    Gun { kind: Kind::Mortar, item: 1_459_828_804, prefab: 3_181_101_008, ammo: 963_150_711, reload_ms: 2_667 },
];

pub async fn siege(bot: &mut Bot) -> Result<()> {
    let gun = &GUNS[bot.rng.below(GUNS.len())];
    bot.ensure_item(gun.ammo, 5).await?;
    let Some(ent) = deploy(bot, gun).await? else {
        return super::skipped(bot, "siege", "not deployed");
    };
    step_behind(bot, &ent).await?;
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
        Kind::Mortar => {}
    }
    let admin = if gun.kind == Kind::Ballista { "ballistagun.reload 1" } else { "cannon.adminfire" };
    bot.intent("console", admin.split(' ').next().unwrap_or(admin), json!(admin), 0, 1_200, |c| c.console(admin))
        .await?;
    precond::dismount(bot).await?;
    bot.kill_entity(ent.id).await?;
    Ok(())
}

/// A foundation, then the gun on it: `ballistagun.static` wants a construction under it
/// (`SocketMod_AreaCheck`), the mortar level ground (1°). Gotcha: not `entity.spawn` — an
/// ownerless gun's `BallistaGun.ServerTick` runs `IsSeatClipping` and dismounts its rider.
async fn deploy(bot: &mut Bot, gun: &Gun) -> Result<Option<Near>> {
    let up = PVec3 { x: 0.0, y: 1.0, z: 0.0 };
    for round in 0..3 {
        if round > 0 {
            leave_for_far_spot(bot).await?;
        }
        let near = bot.view().near.into_iter().find(|n| n.prefab == prefab::FOUNDATION && n.dist < 8.0);
        let f = match near {
            Some(f) => f,
            None => {
                give_wood(bot).await?;
                match place_new(bot, item::BUILDING_PLAN, prefab::FOUNDATION, None).await? {
                    Some(f) => f,
                    None => continue,
                }
            }
        };
        if let Some(g) = place_new(bot, gun.item, gun.prefab, Some((&f, up.clone()))).await? {
            bot.holster().await?;
            return Ok(Some(g));
        }
    }
    bot.holster().await?;
    Ok(None)
}

/// Other templates spend the kit's wood (`ensure_item` only tops up at zero); a twig
/// foundation costs 50.
async fn give_wood(bot: &mut Bot) -> Result<()> {
    let line = format!("inventory.giveid {} 200", item::WOOD);
    bot.intent("setup", "inventory.giveid", json!([item::WOOD, 200]), 0, 700, |c| c.console(&line)).await?;
    Ok(())
}

/// Places `prefab` from `item` near us (on `on`'s surface when given) and returns it; retries
/// elsewhere, and leaves a no-build spot.
async fn place_new(bot: &mut Bot, item: i32, prefab: u32, on: Option<(&Near, PVec3)>) -> Result<Option<Near>> {
    let Some(h) = bot.wield(item, 1).await? else { return Ok(None) };
    for _ in 0..4 {
        let before = bot.view();
        let o = match &on {
            Some((t, n)) => {
                let (stand, at) = on_top(&bot.view().pos, &t.pos);
                bot.teleport_exact(stand.x, stand.y, stand.z).await?;
                bot.idle(3_000).await?;
                bot.place_on(h.entity, prefab, &at, (t.id, 0), n.clone()).await?
            }
            None => {
                let at = bot.ground_ahead(3.0);
                bot.place_on_ground(h.entity, prefab, &at).await?
            }
        };
        for _ in 0..8 {
            if let Some(n) = bot.new_entity(&before, prefab, 12.0) {
                return Ok(Some(n));
            }
            if !o.toasts.is_empty() {
                break;
            }
            bot.idle(150).await?;
        }
        // Under a World mesh (AntiHack.IsInsideMesh) or a sloped block: this foundation won't do.
        if on.is_some() && o.toasts.iter().any(|t| t.contains("inside objects") || t.contains("even ground")) {
            return Ok(None);
        }
        // Rally spots predate the monuments' no-build volumes ("Cannot build this close to Harbor").
        if on.is_none() && o.toasts.iter().any(|t| t.contains("close to")) {
            leave_for_far_spot(bot).await?;
        }
        // Planner refuses while a movement violation is recent (TriggeredMovementAntiHack).
        if o.toasts.iter().any(|t| t.contains("Anti hack")) {
            bot.idle(3_000).await?;
        }
    }
    Ok(None)
}

async fn leave_for_far_spot(bot: &mut Bot) -> Result<()> {
    let v = bot.view();
    let far: Vec<(f32, f32)> =
        bot.sh.spots.iter().copied().filter(|&(x, z)| (x - v.pos.x).hypot(z - v.pos.z) > 300.0).collect();
    let to = match bot.rng.pick(&far) {
        Some(&p) => p,
        None => {
            let a = bot.rng.range_f32(0.0, std::f32::consts::TAU);
            let (x, z) = (v.pos.x + 300.0 * a.cos(), v.pos.z + 300.0 * a.sin());
            bot.sh.ground.as_ref().and_then(|g| g.rally_near(x, z)).unwrap_or((x, z))
        }
    };
    // The scenario loop walks back to the group's rally: move it, not only us.
    let rally = bot.sh.rally_at(to.0, to.1, v.pos.y);
    bot.board().borrow_mut().rally = Some(rally);
    bot.teleport(to.0, v.pos.y, to.1).await?;
    bot.idle(3_000).await
}

/// A foundation's floor over its pivot (its `block-female` socket; the probe-replay hit, 2026-11-03).
const FOUNDATION_TOP: f32 = 0.1;

/// Where to stand on the foundation (its near edge, on its floor) and the point to
/// place at (its centre: the mortar wants construction under every corner). Gotcha: from the
/// terrain beside it the ray to its top clips the edge (Planner.HasLineOfSight).
pub(crate) fn on_top(from: &Vector3, pivot: &Vector3) -> (Vector3, Vector3) {
    let top = Vector3 { y: pivot.y + FOUNDATION_TOP, ..pivot.clone() };
    let (dx, dz) = (from.x - top.x, from.z - top.z);
    let l = dx.hypot(dz).max(1e-3);
    let (ux, uz) = (dx / l, dz / l);
    let stand = Vector3 { x: top.x + ux * 1.3, y: top.y + 0.05, z: top.z + uz * 1.3 };
    let at = Vector3 { x: top.x, y: top.y + 0.01, z: top.z };
    (stand, at)
}

/// To 0.8 m behind the gun (it faces away from us), staying on the floor: AttemptMount wants us
/// within `maxMountDistance` (1.5) of its anchor, and a walk would snap us to the terrain below.
async fn step_behind(bot: &mut Bot, gun: &Near) -> Result<()> {
    let me = bot.view().pos;
    let (dx, dz) = (me.x - gun.pos.x, me.z - gun.pos.z);
    let l = dx.hypot(dz).max(1e-3);
    bot.teleport_exact(gun.pos.x + dx / l * 0.8, me.y, gun.pos.z + dz / l * 0.8).await?;
    bot.idle(3_000).await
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

/// The static ballista's muzzle (`ValidateFirePos` wants the shot within 0.4 m of it) and its aim.
/// Node chain from truth components.json `BallistaNodes` (26139947): the root is the yaw node, then
/// the rig at (0, 1.0872, 0.0035), the pitch node `motion` and `Muzzle` at (0, 0.1858, 1.1215)
/// under it. A gun turned to its aim has `motion.rotation` = LookRotation(aim, up).
fn ballista_muzzle(pos: &Vector3, yaw_deg: f32, aim: &Vector3) -> (Vector3, Vector3) {
    const RIG: (f32, f32) = (1.0872, 0.0035);
    const MUZZLE: (f32, f32) = (0.1858, 1.1215);
    let (sy, cy) = yaw_deg.to_radians().sin_cos();
    let l = (aim.x * aim.x + aim.y * aim.y + aim.z * aim.z).sqrt().max(1e-6);
    let f = Vector3 { x: aim.x / l, y: aim.y / l, z: aim.z / l };
    let flat = f.x.hypot(f.z).max(1e-6);
    let up = Vector3 { x: -f.y * f.x / flat, y: flat, z: -f.y * f.z / flat };
    let at = |a: f32, b: f32, c: f32| a + b * MUZZLE.0 + c * MUZZLE.1;
    let muzzle = Vector3 {
        x: at(pos.x + sy * RIG.1, up.x, f.x),
        y: at(pos.y + RIG.0, up.y, f.y),
        z: at(pos.z + cy * RIG.1, up.z, f.z),
    };
    (muzzle, f)
}

/// `SERVER_FireClientProjectile` from the muzzle along the gun's last snapshot aim (else from in
/// front of the eyes along the look).
async fn fire_bolt(bot: &mut Bot, seat: u64, ammo: i32) -> Result<()> {
    let gun = bot.client()?.cache.get(seat).cloned();
    let (start, f) = match gun.as_ref().and_then(|g| Some((g, g.aim_dir.clone()?))) {
        Some((g, aim)) => ballista_muzzle(&g.pos, g.rot.y, &aim),
        None => {
            let from = eye(&bot.view());
            let f = bot.client()?.mover_mut().map(|m| m.look()).unwrap_or(Vector3 { x: 0.0, y: 0.0, z: 1.0 });
            (Vector3 { x: from.x + f.x, y: from.y + f.y, z: from.z + f.z }, f)
        }
    };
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
