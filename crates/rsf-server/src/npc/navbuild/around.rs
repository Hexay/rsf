//! What the bake's tiles take from the entities: listed on the sim thread over as many ticks as it takes, then
//! read by the workers. An entity that changes meanwhile asks for its tiles again, and those wait for the next list.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_nav::build::params::Grid;

use super::bake::Parts;
use super::cells::Cells;
use super::collect::{self, Collected, Seen};
use super::gates::{self, GridDoor};
use super::indnav::NavTile;
use super::statics::Aabb;

/// What tile `t` of `grid` is built from: its box and the border round it.
pub(super) fn tile_box(grid: &Grid, [tx, ty]: [i32; 2]) -> Aabb {
    let b = grid.expand(grid.tile_bounds(tx, ty));
    (b.min(), b.max())
}

#[derive(Default)]
pub struct Around {
    todo: std::vec::IntoIter<(u64, Entity, u32)>,
    /// The tiles it is for; `None`: the whole map's.
    tiles: Option<Cells>,
    seen: Vec<Seen>,
    cells: Cells,
    doors: Vec<GridDoor>,
    /// The deep sea's terrain, which changes as its islands come and go.
    pub(super) deep: Arc<Vec<i16>>,
}

impl Around {
    pub(super) fn begin(world: &mut World, parts: &Parts<'_>, tiles: Option<&[NavTile]>) -> Self {
        Self {
            todo: collect::ids(world).into_iter(),
            tiles: tiles.map(|t| Cells::new(t.iter().map(|&(n, t)| Some(tile_box(parts.grid_of(n), t))))),
            doors: gates::grid_doors(&parts.inputs.doors, world, collect::pose, |_| true),
            deep: crate::deep_sea_terrain::layer_at(world, parts.inputs.terrain.height_res),
            ..Default::default()
        }
    }

    /// Lists some more; whether the list is complete.
    pub(super) fn go_on(&mut self, world: &World, parts: &Parts<'_>) -> bool {
        for id in self.todo.by_ref().take(4) {
            let Some(l) = collect::live_one(world, parts.inputs, parts.lib, id) else { continue };
            if !l.may_reach(|b| self.tiles.as_ref().is_none_or(|t| t.may_touch(b))) {
                continue;
            }
            let seen = l.see(world, parts.inputs, parts.lib);
            if let Some(b) = seen.aabb() {
                self.cells.push(Some(b));
                self.seen.push(seen);
            }
        }
        self.todo.len() == 0
    }

    /// The entities' part of the tile with box `aabb`.
    pub(super) fn tile(&self, lib: &rsf_physics::library::ColliderLibrary, aabb: &Aabb) -> Collected {
        let near = self.cells.near(aabb);
        collect::gather(near.into_iter().filter_map(|i| self.seen.get(i as usize)), &self.doors, lib, aabb)
    }
}
