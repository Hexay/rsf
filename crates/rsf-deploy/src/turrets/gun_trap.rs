//! `GunTrap`: a scan-queue think that fires `numPellets` 10-damage bullets (one ammo item) at a
//! player its trigger sees, 0.5 s apart; `Reserved4` marks the shot for 0.5 s.

use super::{CachedPrivilege, TRIGGERED, TurretEnv, add, occupants, scale, sees_player, set_flag_scoped, sub};
use crate::env::traced;

/// `FireBullet`'s TraceAll mask.
pub const BULLET_MASK: i32 = 1220225793;
/// `Rust.DamageType.Bullet`
pub const BULLET: i32 = 9;
const TRIGGER_COOLDOWN: f32 = 0.5;

/// A gun trap prefab's fields.
#[derive(Debug, Clone, PartialEq)]
pub struct GunTrapDef {
    pub num_pellets: i32,
    pub aim_cone: i32,
    /// `ammoType` (item id).
    pub ammo_type: i32,
    pub gun_fire_effect: String,
    /// `StringPool.Get(muzzlePos.gameObject.name)`
    pub muzzle_bone: u32,
}

impl Default for GunTrapDef {
    fn default() -> Self {
        Self { num_pellets: 15, aim_cone: 30, ammo_type: 0, gun_fire_effect: String::new(), muzzle_bone: 0 }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GunTrap {
    pub id: u64,
    pub def: GunTrapDef,
    pub flags: i32,
    pub triggered_time: f32,
    pub trigger_cooldown: f32,
    pub privilege: CachedPrivilege,
}

impl GunTrap {
    /// `GunTrap.IsTriggered`
    pub fn is_triggered(&self) -> bool {
        self.flags & TRIGGERED != 0
    }
}

/// What the gun trap ports ask besides [`TurretEnv`].
pub trait GunTrapEnv: TurretEnv {
    /// `inventory.itemList` as (item id, amount), in list order.
    fn items(&mut self, trap: u64) -> Vec<(i32, i32)>;
    /// `itemList[index].UseItem()`
    fn use_item(&mut self, trap: u64, index: usize);
    fn base_server_init(&mut self, trap: u64);
    fn base_do_server_destroy(&mut self, trap: u64);
    /// `updateGunTrapWorkQueue.Add` / `.Remove`
    fn scan_queue_add(&mut self, trap: u64);
    fn scan_queue_remove(&mut self, trap: u64);
    /// `Effect.server.Run(path, trap, bone, zero, zero)`
    fn run_effect_on(&mut self, path: &str, trap: u64, bone: u32);
    /// `muzzlePos` world (position, forward).
    fn muzzle(&mut self, trap: u64) -> ([f32; 3], [f32; 3]);
    /// `AimConeUtil.GetModifiedAimConeDirection(cone, forward)`
    fn aim_cone_direction(&mut self, cone: f32, forward: [f32; 3]) -> [f32; 3];
    /// `ClientRPC(RpcTarget.NetworkGroup("CLIENT_FireGun"), end)`
    fn rpc_fire_gun(&mut self, trap: u64, end: [f32; 3]);
    /// `entity.OnAttacked(new HitInfo(trap, entity, type, amount, point))`
    fn attack(&mut self, trap: u64, target: u64, damage_type: i32, amount: f32, point: [f32; 3]);
    /// `Effect.server.ImpactEffect` of a flesh hit (point, -normal).
    fn impact_effect(&mut self, point: [f32; 3], normal: [f32; 3]);
}

fn ammo_index(env: &mut dyn GunTrapEnv, t: &GunTrap) -> Option<usize> {
    env.items(t.id).iter().position(|&(id, n)| id == t.def.ammo_type && n > 0)
}

/// port: GunTrap.CanFire — an `ammoType` item with an amount.
pub fn can_fire(env: &mut dyn GunTrapEnv, t: &GunTrap) -> bool {
    traced(env, "GunTrap.CanFire", t.id, &[], |env| ammo_index(env, t).is_some())
}

/// port: GunTrap.UseAmmo
pub fn use_ammo(env: &mut dyn GunTrapEnv, t: &GunTrap) -> bool {
    traced(env, "GunTrap.UseAmmo", t.id, &[], |env| {
        let Some(i) = ammo_index(env, t) else { return false };
        env.use_item(t.id, i);
        true
    })
}

/// port: GunTrap.ServerInit
pub fn server_init(env: &mut dyn GunTrapEnv, t: &GunTrap) {
    traced(env, "GunTrap.ServerInit", t.id, &[], |env| {
        env.base_server_init(t.id);
        env.scan_queue_add(t.id);
    })
}

/// port: GunTrap.DoServerDestroy
pub fn do_server_destroy(env: &mut dyn GunTrapEnv, t: &GunTrap) {
    traced(env, "GunTrap.DoServerDestroy", t.id, &[], |env| {
        env.base_do_server_destroy(t.id);
        env.scan_queue_remove(t.id);
    })
}

/// port: GunTrap.GunTrapScanWorkQueue.RunJob
pub fn run_job(env: &mut dyn GunTrapEnv, t: &mut GunTrap) {
    traced(env, "GunTrap.GunTrapScanWorkQueue.RunJob", t.id, &[], |env| {
        if env.queue_should_add(t.id) {
            server_think(env, t);
        }
    })
}

/// port: GunTrap.SetTriggered
pub fn set_triggered(env: &mut dyn GunTrapEnv, t: &mut GunTrap, triggered: bool) {
    traced(env, "GunTrap.SetTriggered", t.id, &[("triggered", triggered.into())], |env| {
        if triggered && can_fire(env, t) {
            t.triggered_time = env.realtime();
        }
        let on = triggered && can_fire(env, t);
        set_flag_scoped(env, t.id, &mut t.flags, TRIGGERED, on);
    })
}

/// port: GunTrap.CheckTrigger — the ammo test after the contents test.
pub fn gun_trap_check_trigger(env: &mut dyn GunTrapEnv, t: &mut GunTrap) -> bool {
    traced(env, "GunTrap.CheckTrigger", t.id, &[], |env| {
        let Some(contents) = occupants(env, t.id) else { return false };
        if !can_fire(env, t) {
            return false;
        }
        sees_player(env, t.id, &mut t.privilege, contents, None)
    })
}

/// port: GunTrap.ServerThink
pub fn server_think(env: &mut dyn GunTrapEnv, t: &mut GunTrap) {
    traced(env, "GunTrap.ServerThink", t.id, &[], |env| {
        if t.is_triggered() && env.realtime() - t.triggered_time > TRIGGER_COOLDOWN {
            set_triggered(env, t, false);
        }
        let now = env.realtime();
        // `!(cooldown > now)`: a NaN cooldown passes.
        if t.trigger_cooldown.partial_cmp(&now) != Some(std::cmp::Ordering::Greater) && can_fire(env, t) && gun_trap_check_trigger(env, t) {
            set_triggered(env, t, true);
            fire_weapon(env, t);
            t.trigger_cooldown = env.realtime() + TRIGGER_COOLDOWN;
        }
    })
}

/// port: GunTrap.FireWeapon
pub fn fire_weapon(env: &mut dyn GunTrapEnv, t: &GunTrap) {
    traced(env, "GunTrap.FireWeapon", t.id, &[], |env| {
        if !use_ammo(env, t) {
            return;
        }
        let path = t.def.gun_fire_effect.clone();
        env.run_effect_on(&path, t.id, t.def.muzzle_bone);
        for _ in 0..t.def.num_pellets {
            fire_bullet(env, t);
        }
    })
}

/// port: GunTrap.FireBullet — from 0.25 behind the muzzle along a coned direction (300 m); every
/// combat entity hit before a blocker takes 10 bullet damage.
pub fn fire_bullet(env: &mut dyn GunTrapEnv, t: &GunTrap) {
    let (pos, fwd) = env.muzzle(t.id);
    let origin = sub(pos, scale(fwd, 0.25));
    let dir = env.aim_cone_direction(t.def.aim_cone as f32, fwd);
    env.rpc_fire_gun(t.id, add(origin, scale(dir, 300.0)));
    for h in env.trace_all(origin, dir, 0.1, 300.0, BULLET_MASK) {
        let Some(e) = h.entity else { break };
        if e.id == t.id {
            continue;
        }
        if e.combat {
            env.attack(t.id, e.id, BULLET, 10.0, h.point);
            if e.flesh {
                env.impact_effect(h.point, h.normal.map(|x| -x));
            }
        }
        if e.blocks_projectiles {
            break;
        }
    }
}
