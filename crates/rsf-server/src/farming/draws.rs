//! Lockstep's shared stream lent to the farm (`rand::shared`): each keyed farm draw seeks vanilla's
//! census state for its `Type.Method` (or its RunUpdate/CalculateRainFactor jitter key), and the
//! draw log gets one record per keyed call.

use std::any::Any;
use std::panic::Location;

use bevy_ecs::prelude::*;
use rsf_farm::model::Farm;
use rsf_farm::rng::{Seek, UnityRandom};

use crate::determinism::census::DO_TICK;
use crate::rand::log::{self, Gen};
use crate::rand::shared::Shared;
use crate::sim::SimTime;

/// The draws before a call's first keyed one: rsf-farm's unkeyed `TimeCachedValue.Get`.
const UNKEYED: &str = "TimeCachedValue`1.Get";

struct Fill {
    shared: Shared,
    frame: u64,
    /// Draw-log segments, key and the state before its draws, and the state each one ended at.
    segs: Vec<(String, [u32; 4])>,
    ends: Vec<[u32; 4]>,
    /// In the growable queue's slot: vanilla's states for its unkeyed draws, in order
    /// (`Shared::queue_draws`); past them the stream runs on.
    queue: Vec<[u32; 4]>,
}

impl Fill {
    fn start_seg(&mut self, key: &str, g: &UnityRandom) {
        self.segs.push((key.to_owned(), g.s));
    }
}

impl Seek for Fill {
    fn seek(&mut self, key: &str, g: &mut UnityRandom) {
        self.ends.push(g.s);
        self.shared.seek_at(self.frame, key, &mut g.s);
        self.start_seg(key, g);
    }

    fn seek_unkeyed(&mut self, g: &mut UnityRandom) {
        if self.queue.is_empty() {
            return;
        }
        self.ends.push(g.s);
        g.s = self.queue.remove(0);
        self.start_seg(UNKEYED, g);
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

/// Lends the world's shared stream to `fm` (its state and a [`Fill`] seeker); `None` off
/// lockstep. `queue`: the call is the growable queue's slot. Hand it back with [`give_back`].
pub fn lend(world: &mut World, fm: &mut Farm, queue: bool) -> Option<UnityRandom> {
    let mut shared = world.remove_resource::<Shared>()?;
    let own = fm.rng;
    fm.rng.s = shared.g.s;
    let frame = world.resource::<SimTime>().frame;
    let segs = vec![(UNKEYED.to_owned(), fm.rng.s)];
    let queue = if queue { shared.queue_draws(frame) } else { Vec::new() };
    fm.seeker = Some(Box::new(Fill { shared, frame, segs, ends: Vec::new(), queue }));
    Some(own)
}

/// The advanced stream back to the world (logged per keyed call), `own` back to the farm.
#[track_caller]
pub fn give_back(world: &mut World, fm: &mut Farm, own: UnityRandom) {
    let at = Location::caller();
    let Some(Ok(fill)) = fm.seeker.take().map(|s| s.into_any().downcast::<Fill>()) else { return };
    let Fill { mut shared, mut ends, segs, .. } = *fill;
    ends.push(fm.rng.s);
    shared.g.s = fm.rng.s;
    fm.rng = own;
    world.insert_resource(shared);
    for ((key, s0), s1) in segs.iter().zip(ends) {
        if *s0 != s1 {
            let (site, key) = if key.starts_with(DO_TICK) { (DO_TICK, Some(key.as_str())) } else { (key.as_str(), None) };
            log::record_keyed(world, site, key, Gen::Shared, *s0, s1, at);
        }
    }
}
