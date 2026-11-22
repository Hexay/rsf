//! `NpcShootingComponent.Update` (split from shooting.rs for size).

use super::shooting::{ShootEnv, Shooting, get_entity_point_to_shoot_at, should_reload};
use crate::agent::rotation::look_rotation_native;
use crate::math;
use rsf_physics::Vec3;
use rsf_unity::arr::angle;
use rsf_unity::unity::matrix;

const SITE: &str = "Rust.Ai.Gen2.NpcShootingComponent.Update";

/// port: Rust.Ai.Gen2.NpcShootingComponent.Update
pub fn update(s: &mut Shooting, env: &mut impl ShootEnv) {
    if !env.is_server() {
        return;
    }
    if !env.weapon_parented() && env.log_issues() {
        // TODO(exact): vanilla formats the weapon and entity ToString().
        env.log_error("Weapon of entity was not parented to the entity.".into());
    }
    if env.dead() || s.is_reloading(env) {
        return;
    }
    if s.toggle_light_at_night {
        if env.is_night() && !env.lights_on() {
            env.set_lights_on(true);
        } else if env.is_day() && env.lights_on() {
            env.set_lights_on(false);
        }
    }
    let weapon = env.weapon();
    let Some(target) = env.find_target() else {
        s.reset();
        if should_reload(weapon.as_ref(), 0.5) {
            s.reload(env);
        }
        return;
    };
    let Some(status) = env.visibility_status(target) else { return };
    if should_reload(weapon.as_ref(), 0.5) && !status.is_aware() && status.time_not_visible > 6.0 {
        s.reload(env);
        return;
    }
    if !s.allow_shooting || env.agent_sprinting() || env.has_attack_cooldown() {
        return;
    }
    let now = env.now();
    if now > s.burst_end_time && now < s.next_burst_begin_time {
        return;
    }
    let Some(lkp) = env.find_lkp(target, false, false, true) else { return };
    let seen = status.is_visible() && status.is_aware();
    let recent = !s.only_shoot_if_target_is_visible && status.time_not_visible <= 5.0;
    let pos = env.position();
    let fwd = math::rotate(env.rotation(), [0.0, 0.0, 1.0]);
    let flat = math::sub(lkp, pos);
    if (!seen && !recent) || angle(fwd, [flat[0], 0.0, flat[2]]) > 5.0 {
        return;
    }
    let Some(weapon) = weapon else { return };
    let point = get_entity_point_to_shoot_at(env.bounds_extents(target), lkp);
    let mut aim = point;
    let ratio = math::remap_clamped(math::distance(pos, lkp), 0.0, weapon.effective_range, 0.0, 1.0);
    let mut miss = false;
    if seen {
        let (mut sx, mut sy) = (0.1f32, 0.1f32);
        miss = s.check_if_should_miss(env, target, ratio, lkp);
        if miss {
            let e = env.bounds_extents(target);
            sx += e[0];
            sy += e[1];
        }
        aim = math::add(aim, s.calculate_spread_offset(env, point, sx, sy));
    } else {
        aim = math::add(aim, s.calculate_spread_offset(env, point, 0.1, 0.1));
    }
    let muzzle = s.get_muzzle_estimated_position_on_server(env, lkp, false);
    if !miss && !s.can_shoot_from_at(env, muzzle, aim) {
        let Some(l2) = env.find_lkp(target, true, false, false) else { return };
        aim = l2;
    }
    let q = rsf_unity::arr::quat4(look_rotation_native(math::sub(aim, muzzle)));
    let m = matrix::trs(rsf_unity::arr::vec3(muzzle), q, Vec3::ONE);
    let forward = rsf_unity::unity::multiply_vector(&[m[0], m[1], m[2]], rsf_unity::unity::FORWARD);
    env.server_use(s.damage_modifier, [m[0][3], m[1][3], m[2][3]], rsf_unity::arr::arr(forward));
    env.client_rpc("CL_Attack");
    if status.is_aware() && status.is_visible() {
        env.on_npc_weapon_shot(target, aim);
    }
    if should_reload(env.weapon().as_ref(), 0.0) {
        s.reset();
        s.reload(env);
    }
    if now >= s.next_burst_begin_time {
        let d = weapon.repeat_delay;
        let (burst, gap) = if ratio < 0.5 {
            (env.range_int(SITE, 3, 10) as f32 * d, (0.3, 0.4))
        } else if ratio < 1.0 {
            (env.range_int(SITE, 3, 6) as f32 * d, (0.5, 1.2))
        } else {
            (d, (0.5, 1.5))
        };
        s.burst_end_time = now + f64::from(burst);
        s.next_burst_begin_time = s.burst_end_time + f64::from(env.range(SITE, gap.0, gap.1));
    }
}
