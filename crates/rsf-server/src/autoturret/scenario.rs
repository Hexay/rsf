//! A turret's `rsf.call` / `rsf.set` (`scenario`), as vanilla's reflection runs them.

use bevy_ecs::prelude::*;

use rsf_physics::Vec3;

use super::{Brain, fire, weapon, with_brain};

fn floats(s: &str) -> Option<Vec<f32>> {
    s.split(',').map(|x| x.parse().ok()).collect()
}

/// `rsf.call <turret> FireAttachedGun <targetPos> <aimCone> [target damageModifier speedModifier]`
/// (`FireAttachedGun` ignores `targetPos` and `aimCone`), `PlayerStoppedLooting <player>`.
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String]) -> Option<bool> {
    world.get::<Brain>(e)?;
    if method == "PlayerStoppedLooting" {
        weapon::player_stopped_looting(world, e);
        return Some(true);
    }
    if method != "FireAttachedGun" {
        return None;
    }
    let arg = |i: usize, default: f32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default);
    let (damage, speed) = (arg(3, 1.0), arg(4, 1.0));
    let fired = with_brain(world, e, |w, b| {
        let Some((gun, ..)) = weapon::gun(w, b) else { return };
        fire::fire_attached_gun(w, e, b, gun, None, damage, speed);
    });
    Some(fired.is_some())
}

/// `rsf.set <turret> nextIdleAimTime|targetAimDir <value>`.
pub fn set(world: &mut World, e: Entity, field: &str, value: &str) -> Option<bool> {
    let mut b = world.get_mut::<Brain>(e)?;
    match (field, floats(value).as_deref()) {
        ("nextIdleAimTime", _) => match value.parse() {
            Ok(t) => b.next_idle_aim = t,
            Err(_) => return Some(false),
        },
        ("targetAimDir", Some(&[x, y, z])) => b.target_aim_dir = Vec3 { x, y, z },
        ("targetAimDir", _) => return Some(false),
        _ => return None,
    }
    Some(true)
}
