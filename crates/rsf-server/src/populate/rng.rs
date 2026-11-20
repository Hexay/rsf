//! `UnityEngine.Random` as the spawn port draws it: the unpinned stream (lockstep's shared one)
//! under the vanilla method each draw is made in (`SpawnRng::site`), so lockstep's census fill
//! gives every draw vanilla's number.

use std::cell::RefCell;

use bevy_ecs::prelude::*;

use crate::spawn::SpawnRng;

/// The world is shared with the spawn callback (`try_spawn`); each draw borrows it briefly.
pub struct WorldRng<'a, 'w> {
    pub world: &'a RefCell<&'w mut World>,
    pub site: &'static str,
}

/// A recording with `SubFill` calls (`RSF_TAP_RAND_SITES`, fresh boots) pins every draw made
/// inside one, by its enclosing call.
pub const SUB_FILL: &str = "DensitySpawnPopulation.SubFill";

impl WorldRng<'_, '_> {
    fn pinned(&self, world: &World) -> bool {
        !self.site.is_empty() && self.site != "SpawnHandler.SpawnRepeating" && crate::rand::recorded(world, SUB_FILL)
    }
}

impl SpawnRng for WorldRng<'_, '_> {
    fn value(&mut self) -> f32 {
        let mut w = self.world.borrow_mut();
        if self.pinned(&w) {
            return crate::rand::value(&mut w, SUB_FILL);
        }
        crate::rand::unpinned_value(&mut w, self.site)
    }

    fn range_f(&mut self, min: f32, max: f32) -> f32 {
        let mut w = self.world.borrow_mut();
        if self.pinned(&w) {
            return crate::rand::range(&mut w, SUB_FILL, min, max);
        }
        crate::rand::unpinned_range(&mut w, self.site, min, max)
    }

    /// Unity's `Range(n, n)` returns `n` without drawing.
    fn range_i(&mut self, min: i32, max: i32) -> i32 {
        if min == max {
            return min;
        }
        let mut w = self.world.borrow_mut();
        let site = if self.pinned(&w) { SUB_FILL } else { self.site };
        crate::rand::range_int(&mut w, site, min, max)
    }

    fn site(&mut self, site: &'static str) {
        self.site = site;
    }

    fn enter(&mut self, site: &'static str) {
        self.site = site;
        crate::rand::end_call(&mut self.world.borrow_mut(), site);
    }

    fn label(&mut self, name: &str) {
        crate::rand::set_label(&mut self.world.borrow_mut(), SUB_FILL, name);
    }
}
