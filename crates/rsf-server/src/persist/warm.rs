//! A live autosave's `WarmUpEntityCaches`: its records are built a few ms a frame, into `_SaveCache`s that last
//! for this one save. See docs/server/PERSISTENCE.md § Save cache.

use std::time::{Duration, Instant};

use bevy_ecs::prelude::*;

use super::{Persist, boot_cache};

/// The entities in the save list when the save began, the last ones first, and what they have taken so far.
#[derive(Debug, Clone, Default)]
pub struct Warming {
    left: Vec<Entity>,
    pub took: Duration,
    pub frames: u32,
}

impl Warming {
    pub fn left(&self) -> usize {
        self.left.len()
    }
}

fn checked(world: &World) -> bool {
    world.get_resource::<crate::ServerConfig>().is_some_and(|c| c.save_check.is_some())
}

/// The save's first frame: no cache from before it counts (`rsf.savecheck`: all do).
pub(super) fn begin(world: &mut World) {
    if !checked(world) {
        boot_cache::start_empty(world);
    }
    let mut left = boot_cache::live(world);
    left.reverse();
    world.resource_mut::<Persist>().warming = Warming { left, ..Default::default() };
    frame(world);
}

/// port: SaveRestore.WarmUpEntityCaches — one frame of it: `GetSaveCache` of the next entities until the budget is
/// used up. One that dies meanwhile is skipped, a changed one built again and a new one built by `WriteEntities`.
/// False when nothing was left to do.
#[crate::probe::hit]
pub(super) fn frame(world: &mut World) -> bool {
    let mut p = world.resource_mut::<Persist>();
    if p.warming.left.is_empty() {
        return false;
    }
    let budget = Duration::from_secs_f32(p.frame_budget.max(0.0) / 1e3);
    let mut w = std::mem::take(&mut p.warming);
    let start = Instant::now();
    while let Some(e) = w.left.pop() {
        if world.get_entity(e).is_ok() {
            crate::entity::stream::get_save_cache(world, e);
        }
        if start.elapsed() > budget {
            break;
        }
    }
    w.took += start.elapsed();
    w.frames += 1;
    world.resource_mut::<Persist>().warming = w;
    true
}

/// The records are written: a live server keeps no cache.
pub(super) fn end(world: &World) {
    if !checked(world) {
        boot_cache::stop();
    }
}
