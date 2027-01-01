//! A live scarecrow's melee: `ScarecrowNPC.CanAttack` / `Attack` → `BaseMelee.ServerUse` (cooldown
//! `repeatDelay × 2`, `Signal.Attack`, the strike invoked `aiStrikeDelay` later) →
//! `ServerUse_Strike` (two traces along the body's forward, the first hit of another category
//! takes `Σ damageTypes × npcDamageScale` Slash). No scarecrow weapon has a `swingEffect`.
//! A non-flesh hit's impact material is "generic", not its collider's.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::Live;
use super::arms::held;
use crate::clocks::sentry::scan::trace_all_r;
use crate::combat::hit::HitInfo;
use crate::entity::attack::{has_attack_cooldown, start_attack_cooldown};
use crate::entity::bounds::{center_point, eyes_position};
use crate::entity::{Networkable, Transform};
use crate::guns::broadcast::SIGNAL_ATTACK;
use crate::truth::Prefabs;
use crate::world::safe_zone_trigger::in_safe_zone;

pub const STRIKE: &str = "BaseMelee.ServerUse_Strike";
const MASK: i32 = 1_220_225_809;

struct Melee {
    repeat_delay: f32,
    ai_strike_delay: f32,
    attack_radius: f32,
    effective_range: f32,
    damage: f32,
}

fn melee(world: &World, weapon: Entity) -> Option<Melee> {
    let p = world.resource::<Prefabs>().get(world.get::<Networkable>(weapon)?.prefab_id)?;
    let (m, a) = (p.fields.melee.as_ref()?, p.fields.npc.ai_attack?);
    Some(Melee {
        repeat_delay: m.repeat_delay,
        ai_strike_delay: m.ai_strike_delay,
        attack_radius: m.attack_radius,
        effective_range: a.effective_range,
        damage: m.damage_types.iter().map(|d| d.1).sum::<f32>() * a.npc_damage_scale,
    })
}

impl Live<'_> {
    /// port: ScarecrowNPC.CanAttack (never reloads)
    #[crate::probe::hit]
    pub(super) fn melee_can_attack(&mut self, target: u64) -> bool {
        let Some(t) = self.ent(target) else { return false };
        // IsOnCooldown: true without an attack entity
        if held(self.w, self.e).is_none_or(|g| has_attack_cooldown(self.w, g)) || !self.target_in_range(target).0 {
            return false;
        }
        let safe = |e: Entity| in_safe_zone(self.w, e);
        if safe(self.e) || (self.is_player_like(t) && safe(t)) {
            return false;
        }
        crate::entity::guards::visible_from(self.w, t, center_point(self.w, self.e), center_point(self.w, t), f32::INFINITY)
    }

    /// port: ScarecrowNPC.Attack
    /// `ServerRotation = LookRotation(to target)`, then the held weapon's `ServerUse`.
    #[crate::probe::hit]
    pub(super) fn melee_attack(&mut self, target: u64) {
        let Some(to) = self.pos_of(target) else { return };
        let d = rsf_ai::math::sub(to, self.me());
        if rsf_ai::math::magnitude(d) > 0.001 {
            let r = crate::weapons::world_object::look_euler(crate::math::unity::normalized_v(v3(d[0], d[1], d[2])));
            if let Some(mut tf) = self.w.get_mut::<Transform>(self.e) {
                tf.rotation = crate::math::Vec3::new(r.x, r.y, r.z);
            }
        }
        if let Some(g) = held(self.w, self.e) {
            crate::entity::held_port::server_use(self.w, g);
        }
    }
}

/// port: BaseMelee.ServerUse
#[crate::probe::hit]
pub fn server_use(world: &mut World, weapon: Entity) {
    let Some(m) = melee(world, weapon) else { return };
    if has_attack_cooldown(world, weapon) {
        return;
    }
    let Some(owner) = crate::entity::held::owner_player(world, weapon) else { return };
    start_attack_cooldown(world, weapon, Some(owner), m.repeat_delay * 2.0);
    crate::entity::rpc::signal_broadcast(world, owner, SIGNAL_ATTACK, "", 0);
    crate::entity::invoke_handler::cancel_invoke(world, weapon, STRIKE);
    crate::entity::invoke_handler::invoke_randomized(world, weapon, STRIKE, m.ai_strike_delay, -1.0, 0.0);
}

/// port: BaseMelee.ServerUse_Strike
#[crate::probe::hit]
pub fn strike(world: &mut World, weapon: Entity) {
    let Some(owner) = crate::entity::held::owner_player(world, weapon) else { return };
    let Some(m) = melee(world, weapon) else { return };
    let from = eyes_position(world, owner);
    let fwd = crate::combat::player::body_forward(world, owner);
    let category = crate::combat::death::categorize(world, owner);
    for i in 0..2 {
        let (back, radius) = if i == 0 { (0.0, 0.0) } else { (0.2, m.attack_radius) };
        let mut struck = false;
        for (hit, x) in trace_all_r(world, from - fwd * back, fwd, radius, m.effective_range + 0.2, MASK) {
            let Some(x) = x.filter(|&x| x != owner && crate::combat::death::categorize(world, x) != category) else { continue };
            let at = world.get::<Transform>(x).map_or(Vec3::ZERO, |t| t.position.into());
            let start = world.get::<Transform>(owner).map_or(Vec3::ZERO, |t| t.position.into());
            let mut info = HitInfo::new_damage(Some(owner), x, crate::combat::damage::SLASH, m.damage, at, start);
            crate::melee::on_attacked(world, x, &mut info);
            if world.get_entity(x).is_ok() {
                impact(world, weapon, x, hit.point, fwd * -1.0);
            }
            struck = true;
            if world.get_entity(x).is_err() || crate::clocks::sentry::scan::blocks_projectiles(world, Some(x)) {
                break;
            }
        }
        if struck {
            break;
        }
    }
}

/// `ServerUse_OnHit` and `Effect.server.ImpactEffect` of the strike's HitInfo (Flesh on players and NPCs).
fn impact(world: &mut World, weapon: Entity, x: Entity, point: Vec3, normal: Vec3) {
    let flesh = world.get::<crate::entity::player::Player>(x).is_some() || crate::npc::is(world, x);
    let material = if flesh { "Flesh" } else { "generic" };
    let info = HitInfo {
        hit_entity: Some(x),
        hit_position_world: point,
        hit_normal_world: normal,
        hit_material: world.resource::<crate::truth::StringPool>().get(material),
        ..Default::default()
    };
    crate::weapons::chainsaw::server_use_on_hit(world, weapon, info.hit_material);
    crate::combat::effects::impact_effect(world, &info, None);
}
