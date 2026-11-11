//! A site's generator lent to a function that takes one (`ResourceDispenser.GiveResources` &c.).

use std::panic::Location;

use bevy_ecs::prelude::*;

use super::log::{self, Gen};
use super::{Draws, SimStreams, UnityRandom};
use crate::sim::SimRng;

/// The draws a function taking a generator makes.
pub trait Draw {
    fn value(&mut self) -> f32;
    fn range(&mut self, min: f32, max: f32) -> f32;
    fn range_int(&mut self, min: i32, max: i32) -> i32;
}

impl Draw for SimRng {
    fn value(&mut self) -> f32 {
        SimRng::value(self)
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        SimRng::range(self, min, max)
    }
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        SimRng::range_int(self, min, max)
    }
}

impl Draw for UnityRandom {
    fn value(&mut self) -> f32 {
        UnityRandom::value(self)
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        UnityRandom::range(self, min, max)
    }
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        UnityRandom::range_int(self, min, max)
    }
}

/// A site's generator taken out of the world: the recorded call's (pinned) or the site's own
/// [`SimRng`]. Hand it back with [`put`].
pub enum SiteRng {
    Unity(UnityRandom),
    /// Lockstep's shared stream (`super::shared`).
    Shared(UnityRandom),
    Sim(SimRng),
}

impl Draw for SiteRng {
    fn value(&mut self) -> f32 {
        match self {
            Self::Unity(g) | Self::Shared(g) => g.value(),
            Self::Sim(g) => g.value(),
        }
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        match self {
            Self::Unity(g) | Self::Shared(g) => g.range(min, max),
            Self::Sim(g) => g.range(min, max),
        }
    }
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        match self {
            Self::Unity(g) | Self::Shared(g) => g.range_int(min, max),
            Self::Sim(g) => g.range_int(min, max),
        }
    }
}

/// `site`'s generator, opening its next recorded call (as a draw would).
pub fn take(world: &mut World, site: &str) -> SiteRng {
    if let Some(g) = world.get_resource_mut::<Draws>().and_then(|mut d| d.generator(site).map(|(g, _)| *g)) {
        return SiteRng::Unity(g);
    }
    match super::shared::take(world, site) {
        Some(g) => SiteRng::Shared(g),
        None => SiteRng::Sim(world.resource::<SimStreams>().peek(site)),
    }
}

/// Hands back what [`take`] gave, advanced (one draw-log record for all it drew).
#[track_caller]
pub fn put(world: &mut World, site: &str, r: SiteRng) {
    let at = Location::caller();
    match r {
        SiteRng::Shared(g) => {
            let s0 = world.get_resource::<super::shared::Shared>().map_or(g.s, |s| s.g.s);
            super::shared::put(world, g);
            if s0 != g.s {
                log::record(world, site, Gen::Shared, s0, g.s, at);
            }
        }
        SiteRng::Sim(g) => {
            let s0 = world.resource::<SimStreams>().peek(site).state();
            if s0 != g.state() {
                let s1 = g.state();
                world.resource_mut::<SimStreams>().set(site, g);
                log::record(world, site, Gen::Sim, log::sim_words(s0), log::sim_words(s1), at);
            }
        }
        SiteRng::Unity(g) => {
            let Some(mut d) = world.get_resource_mut::<Draws>() else { return };
            let mut prior = None;
            if let Some(s) = d.sites.get_mut(site)
                && let Some((live, _, _)) = s.live.as_mut()
            {
                prior = Some((live.s, s.opened.saturating_sub(1)));
                *live = g;
            }
            d.cursor = Some(g.s);
            if let Some((s0, call)) = prior.filter(|(s0, _)| *s0 != g.s) {
                log::record(world, site, Gen::Pin(call), s0, g.s, at);
            }
        }
    }
}
