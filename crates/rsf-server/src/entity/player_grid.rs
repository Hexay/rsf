//! `BaseEntity.Query.Server`'s `PlayerGrid` (`Spatial.Grid<BasePlayer>`, 32 m cells over 8096 m).
//! A player enters it at ServerInit and changes cell only where vanilla calls `Query.Server.Move`:
//! `BasePlayer.NetworkPositionTick` (a finalized tick that moved or turned it: `PositionDirty`) and
//! `MovePosition` (teleports, mounts, ServerFall). `RespawnAt` leaves it: a respawned player is
//! found in its old cell until one of those runs. TODO: vanilla orders a cell by HashSet slot; ours
//! by net id.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::Vec3 as PVec3;

use super::player::Player;
use super::{Networkable, PositionDirty, Transform};
use crate::math::Vec3;

const CELL: f32 = 32.0;
const CENTER: f32 = 4048.0;
/// `(int)(8096 / 32 + 0.5)`.
const CELLS: i32 = 253;

fn clamp(v: f32) -> i32 {
    crate::math::cast::f32_i32(v).mono_clamp(0, CELLS - 1)
}

/// `Grid.GetNode`'s cell of a position.
pub fn cell(p: Vec3) -> (i32, i32) {
    (clamp((p.x + CENTER) / CELL), clamp((p.z + CENTER) / CELL))
}

/// The cells `Grid.Query` / `Grid.Subscribe` cover around `pos`: `((x0, x1), (z0, z1))`, inclusive.
pub fn cell_rect(pos: PVec3, radius: f32) -> ((i32, i32), (i32, i32)) {
    ((clamp((pos.x + CENTER - radius) / CELL), clamp((pos.x + CENTER + radius) / CELL)), (clamp((pos.z + CENTER - radius) / CELL), clamp((pos.z + CENTER + radius) / CELL)))
}

/// port: BaseEntity.Query.EntityTree.MovePlayer — `Grid.Move`: a player in the grid takes its
/// transform's cell.
#[crate::probe::hit]
pub fn move_player(world: &mut World, e: Entity) {
    move_entity(world, e);
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position) else { return };
    let new = cell(pos);
    let Some(old) = world.get::<Player>(e).and_then(|p| p.grid_cell).filter(|&c| c != new) else { return };
    if let Some(mut p) = world.get_mut::<Player>(e) {
        p.grid_cell = Some(new);
    }
    // Node.Remove's then Node.Add's OnNodeContentsChanged
    crate::npc::brain::wake_trigger::grid_changed(world, old);
    crate::npc::brain::wake_trigger::grid_changed(world, new);
}

/// `EntityTree.Move` from `TransformChanged`: an NPC's `PlayerGrid` cell is its `Grid`'s (both 32 m, both entered in
/// ServerInit), so its change reaches the cells' subscribers; a [`Player`]'s own moves are [`move_player`]'s.
pub fn move_entity(world: &mut World, e: Entity) {
    let Some(cells) = super::entity_tree_port::move_entity(world, e) else { return };
    if world.get::<Player>(e).is_some() || !super::trigger_subclass_port::prefab_is(world, e, "BasePlayer") {
        return;
    }
    for c in cells {
        crate::npc::brain::wake_trigger::grid_changed(world, c);
    }
}

/// `BasePlayer.NetworkPositionTick`'s `Query.Server.Move` for the players about to broadcast a move
/// (before its `ValidBounds` test).
pub fn move_dirty(world: &mut World) {
    let moved: Vec<Entity> = super::net_cached::with_query::<Entity, (With<PositionDirty>, With<Player>), _>(world, |q, w| q.iter(w).collect());
    for e in moved {
        move_player(world, e);
    }
}

/// port: BaseEntity.Query.EntityTree.GetPlayersInSphere(Vector3,float,List,DistanceCheckType,bool) (`Query.Server`'s; pos, r, DistanceCheckType.None) — the grid
/// cells the square covers, x-major; NPCs excluded.
#[crate::probe::hit]
pub fn players_in_grid(world: &mut World, pos: PVec3, radius: f32) -> Vec<Entity> {
    let ((x0, x1), (z0, z1)) = cell_rect(pos, radius);
    let mut found: Vec<((i32, i32, u64), Entity)> = world
        .query::<(Entity, &Networkable, &Player)>()
        .iter(world)
        .filter_map(|(e, n, p)| p.grid_cell.map(|(x, z)| ((x, z, n.id.0), e)))
        .filter(|((x, z, _), _)| (x0..=x1).contains(x) && (z0..=z1).contains(z))
        .collect();
    found.sort_unstable_by_key(|f| f.0);
    found.into_iter().map(|f| f.1).collect()
}
