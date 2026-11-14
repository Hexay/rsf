//! port: BaseProjectile.ServerUse for a live NPC owner: cooldown, ammo, `Signal.Attack`, each
//! projectile's aim cone and `TraceAll` (radius = the projectile's thickness: `useBulletThickness`); hits without an entity, non-Horror NPCs and points the
//! entity is not visible at from the eyes are passed through, the first other is hit
//! (`ProcessHit`, immediate: no ColliderInfo `Shootable` check, no > 0.2 s flight delay) and
//! stops it unless it lets projectiles through. Then the forced projectile effect. Downstream of
//! the aim this is `npc::shots`' pinned path.

use rsf_physics::{Vec3, v3};

use super::Live;
use super::arms::held;
use crate::clocks::sentry::scan::trace_all_r;
use crate::combat::hit::HitInfo;
use crate::entity::attack::AttackCooldown;
use crate::entity::Networkable;
use crate::guns::broadcast::{SIGNAL_ATTACK, forced_projectile_effect, signal_broadcast_with_fallback};
use crate::guns::fired::Modifier;
use crate::guns::magazine::{Magazine, ammo_def, weapon_fields};
use crate::truth::Prefabs;

const MASK: i32 = 1_220_225_793;
const RANGE: f32 = 300.0;
/// `BaseEntity.Signal.DryFire`.
const SIGNAL_DRY_FIRE: i32 = 1;

pub(super) fn server_use(h: &mut Live, damage_scale: f32) {
    let now = h.now();
    let Some(gun) = held(h.w, h.e) else { return };
    if h.w.get::<AttackCooldown>(gun).is_some_and(|c| now < c.next_attack_time) {
        return;
    }
    let (Some(mag), Some(fields)) = (h.w.get::<Magazine>(gun).copied(), weapon_fields(h.w, gun)) else { return };
    if mag.contents <= 0 {
        signal_broadcast_with_fallback(h.w, gun, SIGNAL_DRY_FIRE, 0, None, 0.0);
        h.w.entity_mut(gun).insert(AttackCooldown { next_attack_time: now + 1.0 });
        return;
    }
    let Some(ammo) = ammo_def(h.w, mag.ammo_type) else { return };
    crate::guns::magazine::modify_ammo_count(h.w, gun, -1);
    h.w.entity_mut(gun).insert(AttackCooldown { next_attack_time: now + fields.repeat_delay });
    let eyes = h.eyes();
    let (from, fwd) = (v3(eyes[0], eyes[1], eyes[2]), h.b.eyes.forward());
    let fx = ammo.attack_effect_override.clone().or(fields.attack_fx.clone());
    signal_broadcast_with_fallback(h.w, gun, SIGNAL_ATTACK, 0, fx.as_deref(), fields.max_attack_effect_distance);
    let ai = h.w.get::<Networkable>(gun).and_then(|n| h.w.resource::<Prefabs>().get(n.prefab_id)?.fields.npc.ai_attack);
    let human = h.w.get::<Networkable>(h.e).and_then(|n| h.w.resource::<Prefabs>().get(n.prefab_id)?.fields.npc.human);
    let sight = crate::guns::attachments::sight_aim_cone(h.w, gun);
    let cone = ammo.projectile_spread + fields.get_aim_cone(false, mag.capacity, sight) + ai.map_or(0.0, |a| a.ai_aim_cone) * human.map_or(2.0, |h| h.aim_cone_scale);
    if tracing::enabled!(target: "rsf_server::npc", tracing::Level::DEBUG) {
        tracing::debug!(target: "rsf_server::npc", "npc shot f{} {} eyes {from:?} fwd {fwd:?} cone {cone} at {:?} rot {:?}", h.w.resource::<crate::sim::SimTime>().frame, h.uid, h.me(), h.b.eyes.rotation);
    }
    let scale = damage_scale * fields.damage_scale * ai.map_or(1.0, |a| a.npc_damage_scale);
    for _ in 0..ammo.num_projectiles.max(1) {
        let dir = crate::weapons::launcher::aim_cone_direction(h.w, cone, v3(fwd[0], fwd[1], fwd[2]));
        for (hit, x) in trace_all_r(h.w, from, dir, ammo.projectile.thickness, RANGE, MASK) {
            // TraceAll ignores the owner; the gun is skipped as a child of a player
            let Some(x) = x.filter(|&x| x != h.e && x != gun) else { continue };
            if crate::npc::is(h.w, x) && !crate::npc::is_scarecrow(h.w, x) {
                continue;
            }
            if !crate::entity::guards::visible_from(h.w, x, from, hit.point, RANGE) {
                continue;
            }
            let mut info = HitInfo {
                initiator: Some(h.e),
                weapon: Some(gun),
                do_hit_effects: ammo.projectile.do_hit_effects,
                did_hit: true,
                point_start: from,
                point_end: hit.point,
                hit_position_world: hit.point,
                hit_normal_world: hit.normal,
                hit_entity: Some(x),
                ..Default::default()
            };
            crate::guns::attack::calculate_damage(&ammo.projectile, &mut info, Modifier::of(&fields), 1.0);
            info.damage_types.scale_all(scale);
            if tracing::enabled!(target: "rsf_server::npc", tracing::Level::DEBUG) {
                let (f, to) = (h.w.resource::<crate::sim::SimTime>().frame, h.w.get::<Networkable>(x).map_or(0, |n| n.id.0));
                tracing::debug!(target: "rsf_server::npc", "npc hit f{f} {} -> {to} {:?} dmg {}", h.uid, hit.point, info.damage_types.total());
            }
            crate::npc::shots::process_hit(h.w, x, &ammo, info, true);
            if h.w.get_entity(x).is_err() || crate::clocks::sentry::scan::blocks_projectiles(h.w, Some(x)) {
                break;
            }
        }
        let seed = crate::rand::range_int(h.w, "BaseProjectile.ServerUse", 1, 100);
        let velocity: Vec3 = dir * ammo.projectile_velocity * fields.projectile_velocity_scale;
        forced_projectile_effect(h.w, gun, &ammo.projectile_object, from, velocity, seed, 0.0);
    }
}
