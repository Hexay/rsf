//! Wallpaper on building blocks (BuildingBlock.cs, WallpaperPlanner.cs): each side's paper, placing
//! (`place`), sight (`sight`), pickup (`pickup`), and what takes it off again (`loss`).
//! Side 0 is the soft side, socket `<block>/sockets/wallpaper/1`; side 1 the hard side, `/2`.

pub mod loss;
pub mod pickup;
pub mod place;
pub mod settings;
pub mod sight;

use bevy_ecs::prelude::*;

use super::Block;

/// `wallpaperID`, `wallpaperHealth` and `wallpaperRotation` of one side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paper {
    pub id: u64,
    pub health: f32,
    pub rotation: f32,
}

impl Paper {
    pub const NONE: Self = Self { id: 0, health: -1.0, rotation: 0.0 };
}

/// port: BuildingBlock.HasWallpaper(Int32)
#[crate::probe::hit]
pub fn has_side(world: &World, e: Entity, side: usize) -> bool {
    world.get::<Block>(e).is_some_and(|b| b.paper[side].health > 0.0)
}

/// port: BuildingBlock.HasWallpaper()
#[crate::probe::hit]
pub fn has(world: &World, e: Entity) -> bool {
    has_side(world, e, 0) || has_side(world, e, 1)
}

/// port: BuildingBlock.SetWallpaper — nothing when that side already carries this paper this way round.
#[crate::probe::hit]
pub fn set(world: &mut World, e: Entity, id: u64, side: usize, rotation: f32) {
    let had = has_side(world, e, side);
    let Some(mut b) = world.get_mut::<Block>(e) else { return };
    let p = b.paper[side];
    if had && p.id == id && p.rotation == rotation {
        return;
    }
    b.paper[side] = Paper { id, health: 100.0, rotation };
    changed(world, e);
}

/// port: BuildingBlock.RemoveWallpaper(int) — sent even when the side had none.
#[crate::probe::hit]
pub fn remove(world: &mut World, e: Entity, side: usize) {
    let Some(mut b) = world.get_mut::<Block>(e) else { return };
    b.paper[side] = Paper::NONE;
    changed(world, e);
}

/// The tail both share: the conditional model, `SendNetworkUpdateImmediate`, `RefreshSkin`.
fn changed(world: &mut World, e: Entity) {
    super::skin::redetermine(world, e);
    crate::entity::network::send_network_update_immediate(world, e);
    let name = world.resource::<crate::truth::StringPool>().get("RefreshSkin");
    crate::entity::rpc::rpc_to_group(world, e, name, Vec::new());
}
