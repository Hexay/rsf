//! What the speed check's budget reads of the player besides its model state
//! (BasePlayer.ServerCachePlayerInfo): drag, clothing, modifiers, crawling. The weapon scale is
//! left at 1: vanilla only ever resets `weaponMoveSpeedScale` to it.

use bevy_ecs::prelude::*;
use rsf_antihack::MoveContext;
use rsf_physics::Vec3 as PVec3;

/// `CachedState.MovementModify`: re-read only when the player stands elsewhere than at the last
/// read, so a finalize sees the drag of the triggers it was in when its last move ended.
#[derive(Debug, Clone, Default)]
pub struct CachedDrag {
    at: Option<PVec3>,
    drag: f32,
}

impl CachedDrag {
    pub fn refresh(&mut self, world: &World, e: Entity, pos: PVec3) -> f32 {
        if self.at != Some(pos) {
            *self = Self { at: Some(pos), drag: super::state_port::get_movement_modify(world, e) };
        }
        self.drag
    }
}

/// `ctx` with the player's own speed terms.
/// TODO(exact): `IsSwimming` and `WaterFactor` (ours knows only the ocean at rest). In that ocean the
/// dry formula would undercut vanilla's swimming one, so drag and clothing stay out of it there.
pub fn with_player_terms(world: &World, e: Entity, water_threshold: f32, drag: f32, ctx: MoveContext) -> MoveContext {
    let ctx = MoveContext {
        crawling: crate::combat::wounded::is_crawling(world, e),
        modifiers_movement_multiplier: super::player_move::get_modifiers_movement_multiplier(world, e),
        ..ctx
    };
    if crate::metabolism::environment::water_factor(world, e) >= water_threshold {
        return ctx;
    }
    let (worn, _) = super::player_clothing::worn_terms(world, e);
    MoveContext {
        drag,
        clothing_move_speed_reduction: worn.clothing_move_speed_reduction,
        clothing_water_speed_bonus: worn.clothing_water_speed_bonus,
        ..ctx
    }
}
