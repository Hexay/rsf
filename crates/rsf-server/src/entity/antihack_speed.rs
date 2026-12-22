//! What the speed check's budget reads of the player besides its model state
//! (BasePlayer.ServerCachePlayerInfo): water, drag, clothing, modifiers, crawling. The weapon scale
//! is left at 1: vanilla only ever resets `weaponMoveSpeedScale` to it.

use bevy_ecs::prelude::*;
use rsf_antihack::MoveContext;
use rsf_physics::Vec3 as PVec3;

use super::antihack::AntiHack;

/// `CachedState`'s position-dependent part: re-read only when the player stands elsewhere than at
/// the last read (`LastFramePlayerPos`, first `Vector3.zero`), so a finalize sees the water and
/// triggers its last move ended in.
#[derive(Debug, Clone, Copy, Default)]
pub struct CachedAt {
    pub at: PVec3,
    /// `MovementModify.drag`.
    pub drag: f32,
    /// None: water ours doesn't know (`player_water::factor`).
    pub water_factor: Option<f32>,
    /// `BasePlayer.swimmingState`.
    pub swimming: bool,
}

/// port: BasePlayer.ServerCachePlayerInfo's part for a moved player (`recachePosDependentOnly`).
#[crate::probe::hit]
pub fn refresh(world: &mut World, e: Entity, pos: PVec3) -> CachedAt {
    let Some(was) = world.get::<AntiHack>(e).map(|a| a.cached) else { return CachedAt::default() };
    if rsf_unity::unity::eq_v(was.at, pos) {
        return was;
    }
    let water_factor = crate::world::player_water::factor(world, e, pos);
    let now = CachedAt {
        at: pos,
        drag: super::state_port::get_movement_modify(world, e),
        water_factor,
        swimming: water_factor.is_some_and(|f| super::player_move::evaluate_swimming(world, e, f, was.swimming)),
    };
    if let Some(mut a) = world.get_mut::<AntiHack>(e) {
        a.cached = now;
    }
    now
}

/// `BasePlayer.swimmingState`.
pub fn swimming_state(world: &World, e: Entity) -> bool {
    world.get::<AntiHack>(e).is_some_and(|a| a.cached.swimming)
}

/// `ctx` with the player's own speed terms.
/// TODO(exact): in the deep sea the water is unknown (its waves). The dry formula would undercut
/// vanilla's swimming one there, so drag and clothing stay out of it in the sea at rest.
pub fn with_player_terms(world: &World, e: Entity, water_threshold: f32, cached: CachedAt, ctx: MoveContext) -> MoveContext {
    let ctx = MoveContext {
        crawling: crate::combat::wounded::is_crawling(world, e),
        modifiers_movement_multiplier: super::player_move::get_modifiers_movement_multiplier(world, e),
        swimming: cached.swimming,
        water_factor: cached.water_factor.unwrap_or(0.0),
        ..ctx
    };
    if cached.water_factor.is_none() && crate::metabolism::environment::water_factor(world, e) >= water_threshold {
        return ctx;
    }
    let (worn, _) = super::player_clothing::worn_terms(world, e);
    MoveContext {
        drag: cached.drag,
        clothing_move_speed_reduction: worn.clothing_move_speed_reduction,
        clothing_water_speed_bonus: worn.clothing_water_speed_bonus,
        ..ctx
    }
}
