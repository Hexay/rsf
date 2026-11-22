//! A stationary fireball's radial heat damage.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::{FIRE_EFFECT, PLAYER_SERVER};
use crate::combat::damage::HEAT;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Combat;
use crate::entity::Transform;
use crate::entity::guards::is_visible_from;
use crate::entity::player::{Player, life};
use crate::truth::Prefabs;
use crate::truth::fireball::FireBallFields;
use crate::weapons::explosive::radius::vis_entities;

fn alive_target(world: &World, t: Entity) -> bool {
    if let Some(p) = world.get::<Player>(t) {
        return p.lifestate == life::ALIVE;
    }
    world.get::<Combat>(t).is_some_and(|c| !c.dead && c.health > 0.0)
}

fn prefab_is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

/// port: FireBall.DoRadialDamage — `damagePerSecond × tickRate` heat to every live combat entity
/// on the mask within `radius` of a point `0.75 × radius` above it that can see that point; no
/// vehicle but a siege weapon (a fifth of it); the initiator is its creator, else itself.
#[crate::probe::hit]
pub(super) fn radial_damage(world: &mut World, e: Entity, f: &FireBallFields) {
    let creator = world.get::<super::FireBall>(e).and_then(|b| b.creator);
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |x| x.position.into());
    radial_damage_from(world, e, pos, creator, f);
}

/// `FireBall.Extinguish`'s invoke (`Kill`). InvokeHandlerBase.DoTick only skips a null sender: a
/// `Think` listed after it in the same DoTick still runs on the destroyed ball, whose GameObject
/// goes at the frame's end (deploy-turrets f232: its heat lands after the destroy); no flag of it
/// reaches the net.
pub(super) fn extinguish_invoke(world: &mut World, e: Entity, think: &'static str) {
    let now = crate::determinism::start::time(world);
    let ghost = crate::entity::invoke_handler::due_by(world, e, think, now)
        .then(|| world.get::<super::FireBall>(e).cloned().zip(world.get::<Transform>(e).map(|x| PVec3::from(x.position))))
        .flatten()
        .filter(|(f, pos)| super::is_stationary(world, f, now, *pos));
    crate::entity::kill::kill(world, e);
    if let Some((f, pos)) = ghost {
        radial_damage_from(world, e, pos, f.creator, &f.fields);
    }
}

fn radial_damage_from(world: &mut World, e: Entity, pos: PVec3, creator: Option<Entity>, f: &FireBallFields) {
    let initiator = creator.unwrap_or(e);
    let center = pos + rsf_physics::v3(0.0, f.radius * 0.75, 0.0);
    for t in vis_entities(world, center, f.radius, f.attack_layers | PLAYER_SERVER) {
        if t == e || !alive_target(world, t) || !is_visible_from(world, t, center, f32::INFINITY) {
            continue;
        }
        let siege = prefab_is(world, t, "BaseSiegeWeapon") || prefab_is(world, t, "BallistaGun");
        if (prefab_is(world, t, "BaseVehicle") && !siege) || (f.ignore_npc && ["BaseNpc", "NPCPlayer", "RidableHorse"].iter().any(|n| prefab_is(world, t, n))) {
            continue;
        }
        let amount = f.damage_per_second * f.tick_rate * if siege { 0.2 } else { 1.0 };
        if world.get::<Player>(t).is_some() {
            crate::combat::effects::run_on(world, FIRE_EFFECT, t, 0, rsf_physics::v3(0.0, 1.0, 0.0), PVec3::UP, 0, 0);
        }
        let at: PVec3 = world.get::<Transform>(t).map_or(pos, |x| x.position.into());
        let mut h = HitInfo {
            initiator: Some(initiator),
            did_hit: true,
            hit_position_world: at,
            point_start: pos,
            point_end: at,
            ..Default::default()
        };
        h.damage_types.0[HEAT] += amount;
        crate::plugins::event_hooks::fireball_damage(world, e, t, &mut h);
        crate::melee::on_attacked(world, t, &mut h);
    }
}
