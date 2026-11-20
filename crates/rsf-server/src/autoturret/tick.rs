//! `AutoTurret.TargetTick`: the visibility recheck, then a shot with the attached gun when it
//! bears and is loaded, and the next shot's delay (burst, automatic or not); a sentry fires its
//! fallback weapon (`clocks::sentry::fire`).

use bevy_ecs::prelude::*;

use super::weapon::{ensure_reloaded, gun};
use super::{Brain, aim, fire, scan, time};
use crate::clocks::sentry::fire as sentry_fire;
use crate::clocks::sentry::geom;
use crate::clocks::sentry::scan::aim_offset;
use crate::deployable::ctx;
use crate::guns::magazine::{Magazine, ammo_def};
use crate::truth::projectile::WeaponFields;

/// `IsBurstModeOnly` (no weapon mods) and the burst in progress.
fn bursting(f: &WeaponFields, m: &Magazine, fired: i32) -> bool {
    m.contents > 0 && f.is_burst_weapon && !f.can_change_fire_modes && fired != 0
}

/// port: AutoTurret.TargetTick — train targets and instruments are not ported.
#[crate::probe::hit(vector = super::vector::target_tick)]
pub fn target_tick(world: &mut World, e: Entity, b: &mut Brain) {
    let _p = crate::probe::call(world, "AutoTurret.TargetTick", |w| super::probe_sites::target_tick(w, e, b.aim_dir, scan::target_visible(w, e, b), b.next_vis));
    let Some(t) = b.target else { return };
    let now = f64::from(time(world));
    let rt = super::realtime(world);
    if rt >= b.next_vis {
        b.next_vis = rt + f64::from(crate::rand::range(world, "AutoTurret.TargetTick", 0.2, 0.3));
        let seen = scan::object_visible(world, e, b, t);
        scan::set_target_visible(world, e, b, seen);
        if seen {
            scan::on_target_seen(world, b, t, rt);
        }
    }
    let attached = gun(world, b);
    let burst = attached.as_ref().is_some_and(|(_, f, m)| bursting(f, m, b.weapon.burst_fired));
    ensure_reloaded(world, e, b, true);
    let visible = scan::target_visible(world, e, b);
    // a sentry (`NPCAutoTurret`): its fallback weapon, `GetMaxAngleForEngagement` 15
    let rig = geom::rig(world, e);
    let (angle, max) = match rig {
        Some(r) => (sentry_fire::angle_to_target(world, e, r, b.aim_dir, t), sentry_fire::MAX_ENGAGE_ANGLE),
        None => (aim::angle_to(world, e, b, aim_offset(world, t)), 1.0),
    };
    if now < b.next_shot || !(visible || burst) || (!burst && angle.abs() >= max) {
        return;
    }
    let Some((w, f, m)) = gun(world, b) else {
        b.next_shot = now
            + match rig {
                Some(r) => {
                    sentry_fire::fire_gun(world, e, r, b.aim_dir, t, visible, &mut b.misses);
                    b.last_shot = now;
                    f64::from(sentry_fire::REFIRE)
                }
                None => 1.0,
            };
        return;
    };
    super::spin::warmup_tick(world, w, true);
    if m.contents <= 0 {
        b.weapon.burst_fired = 0;
        b.next_shot = now + 5.0;
        if std::mem::take(&mut b.weapon.out_of_ammo_update) {
            world.entity_mut(w).insert(crate::entity::NetworkDirty);
        }
        return;
    }
    let speed = if ammo_def(world, m.ammo_type).is_some_and(|a| a.projectile_velocity < 100.0) { 2.0 } else { 1.0 };
    if crate::clocks::sentry::scan::alive(world, t) {
        b.last_offset = aim_offset(world, t);
    }
    let pk = ctx::flags(world, e) & rsf_io::graph::RESERVED1 != 0;
    fire::fire_attached_gun(world, e, b, w, pk.then_some(t), 1.0, speed);
    let flags = ctx::flags(world, w);
    let delay = if f.is_burst_weapon && !f.can_change_fire_modes {
        b.weapon.burst_fired += 1;
        let left = world.get::<Magazine>(w).is_some_and(|m| m.contents > 0);
        if b.weapon.burst_fired < 3 && left {
            let next_attack = world.get::<crate::entity::attack::AttackCooldown>(w).map_or(f32::NEG_INFINITY, |c| c.next_attack_time);
            crate::guns::fire::scale_repeat_delay(&f, flags, f.repeat_delay).max(next_attack - now as f32)
        } else {
            b.weapon.burst_fired = 0;
            (f.repeat_delay * 2.0).max(0.4)
        }
    } else {
        b.weapon.burst_fired = 0;
        let d = if f.automatic { f.repeat_delay } else { f.repeat_delay * 1.5 };
        crate::guns::fire::scale_repeat_delay(&f, flags, d)
    };
    b.next_shot = now + f64::from(delay);
    b.weapon.out_of_ammo_update = true;
    b.last_shot = now;
}
