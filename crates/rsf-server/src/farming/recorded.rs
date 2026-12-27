//! A recording's farm draws (`rand::Draws`, tools/replay draws.rs) lent to the farm outside lockstep:
//! a keyed draw of a recorded call runs on vanilla's state, every other one on the farm's own stream.

use std::any::Any;
use std::panic::Location;

use bevy_ecs::prelude::*;
use rsf_farm::model::Farm;
use rsf_farm::rng::{Seek, UnityRandom};

use crate::rand::log::{self, Gen};
use crate::rand::{self, Draws};

const GENES: &str = "GrowableGenes.GenerateRandom";
const DISPENSER: &str = "RandomItemDispenser.DistributeItems";

/// The recorded method (tools/tap RandTap) around the farm's draw `key`.
fn site_of(key: &str) -> Option<&'static str> {
    match key {
        "GrowableGenes.PickWeightedGeneType" => Some(GENES),
        "RandomItemDispenser.TryAward" => Some(DISPENSER),
        _ => None,
    }
}

struct Seg {
    site: &'static str,
    call: usize,
    s0: [u32; 4],
    s1: [u32; 4],
}

struct Recorded {
    draws: Draws,
    /// The farm's own stream while a recorded call has the generator.
    own: [u32; 4],
    live: Option<(&'static str, usize, [u32; 4])>,
    done: Vec<Seg>,
}

impl Recorded {
    /// Ends the recorded draw in flight, if any: its state to the recording, the own stream back.
    fn settle(&mut self, g: &mut UnityRandom) {
        if let Some((site, call, s0)) = self.live.take() {
            self.draws.store(site, g.s);
            self.done.push(Seg { site, call, s0, s1: g.s });
            g.s = self.own;
        }
    }
}

impl Seek for Recorded {
    fn seek(&mut self, key: &str, g: &mut UnityRandom) {
        self.settle(g);
        let Some(site) = site_of(key) else { return };
        if let Some((call, s)) = self.draws.open(site) {
            self.own = g.s;
            g.s = s;
            self.live = Some((site, call, s));
        }
    }

    fn seek_unkeyed(&mut self, g: &mut UnityRandom) {
        self.settle(g);
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

/// `f` with the recording's calls lent to `fm`; plain `f` when it has none of the farm's.
#[track_caller]
pub fn with<R>(world: &mut World, fm: &mut Farm, f: impl FnOnce(&World, &mut Farm) -> R) -> R {
    let at = Location::caller();
    if !rand::recorded(world, GENES) && !rand::recorded(world, DISPENSER) {
        return f(world, fm);
    }
    let draws = std::mem::take(&mut *world.resource_mut::<Draws>());
    fm.seeker = Some(Box::new(Recorded { draws, own: fm.rng.s, live: None, done: Vec::new() }));
    let out = f(world, fm);
    if let Some(Ok(mut r)) = fm.seeker.take().map(|s| s.into_any().downcast::<Recorded>()) {
        r.settle(&mut fm.rng);
        world.insert_resource(r.draws);
        for s in r.done {
            log::record(world, s.site, Gen::Pin(s.call), s.s0, s.s1, at);
        }
    }
    out
}
