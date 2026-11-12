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

impl SpawnRng for WorldRng<'_, '_> {
    fn value(&mut self) -> f32 {
        crate::rand::unpinned_value(&mut self.world.borrow_mut(), self.site)
    }

    fn range_f(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::unpinned_range(&mut self.world.borrow_mut(), self.site, min, max)
    }

    /// Unity's `Range(n, n)` returns `n` without drawing.
    fn range_i(&mut self, min: i32, max: i32) -> i32 {
        if min == max {
            return min;
        }
        crate::rand::range_int(&mut self.world.borrow_mut(), self.site, min, max)
    }

    fn site(&mut self, site: &'static str) {
        self.site = site;
    }
}
