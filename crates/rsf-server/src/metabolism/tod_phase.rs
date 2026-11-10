//! `TOD_Time.timeFraction` at a replayed window's load: not saved, so pinned from the `dateTime`
//! EnvSync networked during the window (`clock_ticks.tod`, every 5 s `UpdateNetwork`) — the
//! first phase whose run over vanilla's recorded frames gives every sample, within a frame of its
//! send (the invoke and TOD_Time.Update run in an unknown order).

use bevy_ecs::prelude::*;

use super::tod::{TodClock, day_length};
use crate::clocks::save_clock::frame_index;
use crate::gather::pins::SpawnPins;

/// Candidate phases per 1/30 s step.
const PHASES: u32 = 256;
/// Frames either side of a sample's frame its value may come from.
const SLACK: usize = 2;

/// The pinned phase; `None` without samples or recorded frames (vanilla's fresh start: 0).
pub fn pin(world: &World, c: &TodClock) -> Option<f32> {
    let clocks = &world.get_resource::<SpawnPins>()?.clocks;
    let start = frame_index(world, world.get_resource::<crate::persist::clocks::LoadedAt>()?.time)?;
    let samples: Vec<(usize, i64)> = clocks.tod.iter().map(|&(k, v)| (k as usize, v)).filter(|&(k, _)| k >= start + SLACK).collect();
    if samples.is_empty() || clocks.frames.is_empty() {
        return None;
    }
    let length = day_length(world, c.day_length)?;
    let dts: Vec<f32> = clocks.frames.iter().map(|&d| f32::from_bits(d)).collect();
    let base = c.loaded.as_deref()?;
    let score = |f: f32| {
        let mut r = base.clone();
        r.fraction = f;
        let mut next = start;
        samples
            .iter()
            .take_while(|&&(k, v)| {
                let mut seen = Vec::new();
                // Before frame `next` the clock is past every earlier one: S(k − 1 − SLACK)..=S(k + SLACK).
                while next <= (k + SLACK + 1).min(dts.len()) {
                    if next + SLACK >= k {
                        seen.push(r.binary());
                    }
                    if let Some(&dt) = dts.get(next) {
                        r.frame(dt, length);
                    }
                    next += 1;
                }
                seen.contains(&v)
            })
            .count()
    };
    let step = 1.0 / 30.0 / PHASES as f32;
    let (best, n) = (0..PHASES).map(|i| (i as f32 * step, score(i as f32 * step))).max_by_key(|&(f, n)| (n, std::cmp::Reverse((f * 1e6) as u32)))?;
    tracing::info!("TOD timeFraction pinned at {best} ({n} of {} networked dateTime samples)", samples.len());
    Some(best)
}
