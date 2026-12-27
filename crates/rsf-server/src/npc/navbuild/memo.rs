//! What every collect works out again: pure in the tile's box or the prefab, for the world's one collider library.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use super::statics::{Aabb, Item};

#[derive(Default)]
pub struct Memo {
    statics: Mutex<HashMap<[u32; 6], Arc<[Item]>>>,
    reach: Mutex<HashMap<u32, f32>>,
}

impl Memo {
    /// The map statics touching `aabb`: `find`'s answer, asked once per box.
    pub fn statics(&self, aabb: &Aabb, find: impl FnOnce() -> Vec<Item>) -> Arc<[Item]> {
        let ([a, b, c], [d, e, f]) = *aabb;
        let mut m = self.statics.lock().unwrap_or_else(PoisonError::into_inner);
        m.entry([a, b, c, d, e, f].map(f32::to_bits)).or_insert_with(|| find().into()).clone()
    }

    /// `prefab`'s reach: `find`'s answer, asked once per prefab.
    pub fn reach(&self, prefab: u32, find: impl FnOnce() -> f32) -> f32 {
        *self.reach.lock().unwrap_or_else(PoisonError::into_inner).entry(prefab).or_insert_with(find)
    }
}
