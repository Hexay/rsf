//! `AutoTurret.FireAttachedGun` → `BaseProjectile.ServerUse` with the centre muzzle as origin
//! (no owner player: the turret is the initiator, `turretDamageScale`).

use bevy_ecs::prelude::*;

use super::{Brain, aim, scan};
use crate::entity::held_port::{UseParams, UsePose, server_use_with};

/// port: AutoTurret.FireAttachedGun
#[crate::probe::hit]
pub fn fire_attached_gun(world: &mut World, e: Entity, b: &Brain, w: Entity, _target: Option<Entity>, damage_modifier: f32, speed_modifier: f32) {
    if !scan::is_online(world, e) || !super::spin::can_shoot(world, w) {
        return;
    }
    let centre = aim::center_muzzle(world, e, b);
    let p = UseParams { damage_modifier, speed_modifier, origin_override: Some(centre), use_bullet_thickness: false, ..UseParams::DEFAULT };
    server_use_with(world, w, &p, UsePose::default());
}
