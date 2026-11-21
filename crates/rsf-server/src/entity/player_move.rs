//! BasePlayer's body offsets, movement speed, water and air factors (breadth pass, unwired).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::bounds::position;
use super::player::{Player, model_flags};
use crate::math::mathf::lerp;
use crate::truth::modifier_defs::Type;

/// `ModelState.Flag.Sprinting`.
const SPRINTING: i32 = 0x10;

/// The BasePlayer fields `GetSpeed` reads that ours doesn't keep elsewhere, at vanilla's initial values.
#[derive(Component, Debug, Clone, Copy)]
pub struct MoveScales {
    pub clothing_move_speed_reduction: f32,
    pub clothing_water_speed_bonus: f32,
    pub weapon_move_speed_scale: f32,
}

impl Default for MoveScales {
    fn default() -> Self {
        Self { clothing_move_speed_reduction: 0.0, clothing_water_speed_bonus: 0.0, weapon_move_speed_scale: 1.0 }
    }
}

fn scales(world: &World, player: Entity) -> MoveScales {
    world.get::<MoveScales>(player).copied().unwrap_or_default()
}

fn ducked(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.model_state.flags & model_flags::DUCKED != 0)
}

/// port: BasePlayer.GetOffset(Boolean)
#[crate::probe::hit]
pub fn get_offset(ducked: bool) -> PVec3 {
    if ducked { v3(0.0, 0.55, 0.0) } else { v3(0.0, 0.9, 0.0) }
}

/// port: BasePlayer.GetCenter(Boolean,Vector3)
#[crate::probe::hit]
pub fn get_center_at(ducked: bool, pos: PVec3) -> PVec3 {
    pos + get_offset(ducked)
}

/// port: BasePlayer.GetCenter(Boolean)
#[crate::probe::hit]
pub fn get_center_ducked(world: &World, player: Entity, ducked: bool) -> PVec3 {
    get_center_at(ducked, position(world, player).unwrap_or_default())
}

/// port: BasePlayer.GetCenter()
#[crate::probe::hit]
pub fn get_center(world: &World, player: Entity) -> PVec3 {
    get_center_ducked(world, player, ducked(world, player))
}

/// port: BasePlayer.GetModifiersMovementMultiplier
#[crate::probe::hit]
pub fn get_modifiers_movement_multiplier(world: &World, player: Entity) -> f32 {
    let num = crate::modifiers::get(world, player).map_or(0.0, |m| m.get_value(Type::MOVE_SPEED, 0.0));
    1.0 + num
}

/// port: BasePlayer.GetSpeed(Single,Single,Single,Boolean,Boolean)
#[crate::probe::hit]
pub fn get_speed_full(world: &World, player: Entity, running: f32, ducking: f32, crawling: f32, is_swimming: bool, include_movement_modify: bool) -> f32 {
    let s = scales(world, player);
    // TODO(exact): needs BaseEntity.GetMovementModify (a TriggerMovement's drag); 0 here.
    let drag = 0.0f32;
    let mut num = 1.0f32;
    num -= s.clothing_move_speed_reduction;
    if is_swimming {
        num += s.clothing_water_speed_bonus;
    }
    let mods = get_modifiers_movement_multiplier(world, player);
    if crawling > 0.0 {
        return lerp(2.8, 0.72, crawling) * num * mods;
    }
    let num2 = lerp(lerp(2.8, 5.5, running), 1.7, ducking) * num * s.weapon_move_speed_scale * mods;
    if !include_movement_modify {
        return num2;
    }
    if !is_swimming {
        return lerp(num2, 0.0, drag.max(s.clothing_move_speed_reduction));
    }
    num2
}

/// port: BasePlayer.GetSpeed(Single,Single,Single)
#[crate::probe::hit]
pub fn get_speed(world: &World, player: Entity, running: f32, ducking: f32, crawling: f32) -> f32 {
    get_speed_full(world, player, running, ducking, crawling, super::standing::is_swimming(world, player), true)
}

/// port: BasePlayer.GetMaxSpeed
#[crate::probe::hit]
pub fn get_max_speed(world: &World, player: Entity) -> f32 {
    get_speed(world, player, 1.0, 0.0, 0.0)
}

/// port: BasePlayer.IsRunning
#[crate::probe::hit]
pub fn is_running(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.model_state.flags & SPRINTING != 0)
}

/// port: BasePlayer.IsSwimming(Single)
#[crate::probe::hit]
pub fn is_swimming_factor(water_factor: f32) -> bool {
    water_factor >= 0.65
}

/// port: BasePlayer.IsSwimming(Single,Single,Boolean)
#[crate::probe::hit]
pub fn is_swimming_upright(water_factor: f32, upright_collider_height: f32, was_swimming: bool) -> bool {
    let num = water_factor * upright_collider_height;
    let num2 = if was_swimming { 0.9 } else { 1.17 };
    num >= num2
}

/// port: BasePlayer.EvaluateSwimming
#[crate::probe::hit]
pub fn evaluate_swimming(world: &World, player: Entity, water_factor: f32, was_swimming: bool) -> bool {
    let upright = super::colliders::PlayerShape::of(world, player) == super::colliders::PlayerShape::Standing;
    if world.get::<crate::vehicle::Mounted>(player).is_some() || !upright {
        return is_swimming_factor(water_factor);
    }
    is_swimming_upright(water_factor, rsf_antihack::player_height(ducked(world, player)), was_swimming)
}

/// port: BasePlayer.WaterFactor()
#[crate::probe::hit]
pub fn water_factor(world: &World, player: Entity) -> f32 {
    // TODO(exact): mounted, needs BaseMountable.WaterFactorForPlayer; this is GetUnmountedWaterFactor either way.
    crate::metabolism::environment::water_factor(world, player)
}

/// port: BasePlayer.IsHeadUnderwater
#[crate::probe::hit]
pub fn is_head_underwater(world: &World, player: Entity) -> bool {
    water_factor(world, player) > 0.75
}

/// port: BasePlayer.AirFactor
#[crate::probe::hit]
pub fn air_factor(world: &World, player: Entity) -> f32 {
    // TODO(exact): needs BaseMountable.BlocksWaterFor / BaseMountable.AirFactor (a mount blocking water caps it).
    if water_factor(world, player) >= 1.0 { 0.0 } else { 1.0 }
}

/// port: BasePlayer.CanMountMountablesNow
#[crate::probe::hit]
pub fn can_mount_mountables_now(world: &World, player: Entity) -> bool {
    if !crate::combat::state::is_dead(world, player) {
        return !crate::combat::wounded::is_wounded(world, player);
    }
    false
}
