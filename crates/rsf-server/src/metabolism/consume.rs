//! `ItemModConsumable` effects on a player: what eating (`ItemModConsume.DoAction`) and the
//! medical tools (`BasePlayer.OnMedicalToolApplied`) apply.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::{Kind, Metabolism};
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::combat::state::{PLAYER_MAX_HEALTH, set_any_health};
use crate::entity::Transform;
use crate::entity::player::Player;
use crate::truth::consume::ConsumableEffect;

fn health(world: &World, e: Entity) -> f32 {
    world.get::<Player>(e).map_or(0.0, |p| p.health)
}

/// `base.health += amount` (the setter clamps and runs `OnHealthChanged`).
pub fn add_health(world: &mut World, e: Entity, amount: f32) {
    let h = health(world, e);
    set_any_health(world, e, h + amount);
}

/// `metabolism.ApplyChange(type, amount, time)`; unknown types are skipped like `FindAttribute`'s
/// null.
pub fn apply_change(world: &mut World, e: Entity, kind: &str, amount: f32) {
    if let Some(k) = Kind::from_name(kind) {
        super::get_mut(world, e).apply_change(k, amount);
    }
}

/// port: ItemModConsume.DoAction's effect loop — each effect scaled by `scale` (the consumed
/// share × condition), skipped when `healthFraction + pending_health.Fraction()` (clamped)
/// exceeds its `onlyIfHealthLessThan`; negative health is a Generic hit from the player itself.
#[crate::probe::hit]
pub fn apply_consumable(world: &mut World, e: Entity, effects: &[ConsumableEffect], scale: f32) {
    for effect in effects {
        let pending = world
            .get::<Metabolism>(e)
            .map_or(0.0, |m| m.pending_health.fraction());
        let fraction = (health(world, e) / PLAYER_MAX_HEALTH + pending).clamp(0.0, 1.0);
        if fraction > effect.only_if_health_less_than {
            continue;
        }
        if effect.kind != "Health" {
            apply_change(world, e, &effect.kind, effect.amount * scale);
        } else if effect.amount < 0.0 {
            self_hit(world, e, -effect.amount * scale);
        } else {
            add_health(world, e, effect.amount * scale);
        }
    }
}

/// `player.OnAttacked(new HitInfo(player, player, Generic, amount, position + forward))`.
fn self_hit(world: &mut World, e: Entity, amount: f32) {
    let pos: PVec3 = world
        .get::<Transform>(e)
        .map_or(PVec3::ZERO, |t| t.position.into());
    let yaw = world
        .get::<Player>(e)
        .map_or(0.0, |p| p.transform_yaw.to_radians());
    let forward = rsf_physics::v3(yaw.sin(), 0.0, yaw.cos());
    let mut hit = HitInfo::new_damage(Some(e), e, damage::GENERIC, amount, pos + forward, pos);
    crate::combat::player::on_attacked(world, e, &mut hit);
}
