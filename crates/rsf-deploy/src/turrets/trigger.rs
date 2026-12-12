//! The trigger check flame turrets and gun traps share: an unauthed, awake, living player in the
//! trigger whose eyes see the turret unblocked (a 9 m trace toward its eye).

use super::{TurretEnv, normalized, sub};

/// `GamePhysics.TraceAll`'s layer mask for the sight check.
pub const SIGHT_MASK: i32 = 1218519297;

/// A player in a turret's trigger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Occupant {
    pub id: u64,
    pub sleeping: bool,
    pub alive: bool,
    /// `transform.position`
    pub pos: [f32; 3],
    /// `eyes.position`
    pub eyes: [f32; 3],
}

/// `RaycastHit.GetEntity()` as the turrets read it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitEntity {
    pub id: u64,
    /// `ShouldBlockProjectiles()`
    pub blocks_projectiles: bool,
    /// `as BaseCombatEntity != null`
    pub combat: bool,
    /// `is BasePlayer || is BaseNpc`
    pub flesh: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub entity: Option<HitEntity>,
    pub point: [f32; 3],
    pub normal: [f32; 3],
    pub distance: f32,
}

/// `_cachedPriv` / `_cacheTimeout`
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CachedPrivilege {
    pub privilege: Option<u64>,
    pub timeout: f32,
}

/// port: FlameTurret.GetCachedPrivilege
/// port: GunTrap.GetCachedPrivilege — a destroyed or 3 s old privilege is looked up again.
pub fn get_cached_privilege(env: &mut dyn TurretEnv, turret: u64, c: &mut CachedPrivilege) -> Option<u64> {
    if let Some(p) = c.privilege
        && env.privilege_destroyed(p)
    {
        c.privilege = None;
    }
    let now = env.realtime();
    if c.privilege.is_none() || now > c.timeout {
        c.privilege = env.get_privilege(turret);
        c.timeout = now + 3.0;
    }
    c.privilege
}

/// Both `CheckTrigger`s' `entityContents` test: `None` when null or empty.
pub fn occupants(env: &mut dyn TurretEnv, turret: u64) -> Option<Vec<Option<Occupant>>> {
    env.trigger_contents(turret).filter(|c| !c.is_empty())
}

/// The body of both `CheckTrigger`s after the contents (and the gun trap's ammo) test;
/// `max_above_eye` = the flame turret's height cutoff (a player above `eye.y + 0.5` is skipped).
pub fn sees_player(env: &mut dyn TurretEnv, turret: u64, c: &mut CachedPrivilege, contents: Vec<Option<Occupant>>, max_above_eye: Option<f32>) -> bool {
    let mut seen = false;
    let mut looked_up = false;
    let mut privilege = None;
    for p in contents.into_iter().flatten() {
        if p.sleeping || !p.alive {
            continue;
        }
        if let Some(above) = max_above_eye
            && p.pos[1] > env.eye_position(turret)[1] + above
        {
            continue;
        }
        if !looked_up {
            looked_up = true;
            privilege = get_cached_privilege(env, turret, c);
        }
        if let Some(pr) = privilege
            && env.privilege_authed(pr, p.id)
        {
            continue;
        }
        let eye = env.eye_position(turret);
        let dir = normalized(sub(eye, p.eyes));
        for h in env.trace_all(p.eyes, dir, 0.0, 9.0, SIGHT_MASK) {
            match h.entity {
                Some(e) if e.id == turret => {
                    seen = true;
                    break;
                }
                Some(e) if !e.blocks_projectiles => {}
                _ => break,
            }
        }
        if seen {
            break;
        }
    }
    seen
}
