//! `BaseCombatEntity.OnAttacked(amount, type, attacker, ignoreShield: false)`'s shield test.

use bevy_ecs::prelude::*;
use rsf_ai::math::{self, V3};

use crate::base::flags::RESERVED6;
use crate::entity::player::Player;

/// The attacker's `transform.position` and `transform.rotation`, as ours' callers hold its pose (a
/// predator's agent), not the euler `Transform`.
#[derive(Debug, Clone, Copy)]
pub struct Attacker {
    pub position: V3,
    pub rotation: [f32; 4],
}

/// port: BaseCombatEntity.ProcessAngleBasedShieldDetection — true: the shield took the hit.
#[crate::probe::hit]
pub fn process_angle_based_shield_detection(world: &mut World, target: Entity, attacker: Attacker) -> bool {
    // `this.ToNonNpcPlayer(out player)`
    if world.get::<Player>(target).is_none() || crate::npc::is(world, target) {
        return false;
    }
    let Some(shield) = crate::entity::player_held::try_get_active_shield(world, target) else { return false };
    // `Shield.IsBlocking()`: `HasFlag(Reserved6)`
    if !crate::entity::state_port::has_flag(world, shield, RESERVED6) {
        return false;
    }
    let Some(me) = crate::entity::bounds::position(world, target) else { return false };
    let me: V3 = [me.x, me.y, me.z];
    let forward = math::rotate(attacker.rotation, [0.0, 0.0, 1.0]);
    let lhs = math::normalize_xz_2d(math::sub(math::sub(attacker.position, math::scale(forward, 1.0)), me));
    let b = crate::combat::player::body_forward(world, target);
    let rhs = math::normalize_xz_2d([b.x, b.y, b.z]);
    if math::dot(lhs, rhs) > 0.0 {
        // TODO(exact): Shield.OnAttacked (ServerSideAttack: block power, Protection.Scale, the owner's
        // OnAttacked, LoseCondition, ClientShieldHit). Unreached: ours never sets Reserved6
        // (Shield.ServerToggleBlock / ShieldBlockTick are unported).
        return true;
    }
    false
}
