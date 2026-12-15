//! `TOD_Time.timeFraction` at a replayed window's load: not saved, so pinned from the `dateTime`
//! EnvSync networked during the window (`clock_ticks.tod`, every 5 s `UpdateNetwork`) — the
//! first phase whose run over vanilla's recorded frames gives every sample, within a frame of its
//! send (the invoke and TOD_Time.Update run in an unknown order), narrowed by probed inventory
//! temperature steps (`clock_ticks.tod_steps`) where recorded. Captures without recorded
//! frames (nor the save's `Time.time`) pin a head start instead (`by_time`), once the pins'
//! clock starts: docs/server/METABOLISM.md § Environment.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::tod::{STEP, TodClock, day_length};
use crate::clocks::save_clock::frame_index;
use crate::gather::pins::SpawnPins;

/// Candidate phases per 1/30 s step.
const PHASES: u32 = 256;
/// Frames either side of a sample's frame its value may come from.
const SLACK: usize = 2;
/// A sample's capture stamp after its send (mean over build2-portal / deaths-woundroll-s15's
/// recorded frames: 2.6 / 2.3 ms).
const LATENCY: f64 = 0.0025;

/// What an update before the pin learns.
pub enum Phase {
    /// `timeFraction` at the load.
    Pinned(f32),
    /// Seconds the clock is ahead of the loaded one at the load (behind when negative), and the
    /// stalls to hold for (`TodClock::stalls`).
    HeadStart(f64, Vec<(f64, f32)>),
    /// No samples (vanilla's fresh start: 0).
    Unpinned,
    /// Send times need the pins' clock, not started yet.
    Wait,
}

pub fn pin(world: &World, c: &TodClock) -> Phase {
    let Some(clocks) = world.get_resource::<SpawnPins>().map(|p| &p.clocks) else { return Phase::Unpinned };
    let loaded = c.loaded.as_deref().map(TodClock::binary);
    if let Some(&(frac, _)) = clocks.tod_frac.iter().find(|&&(_, date)| Some(date) == loaded) {
        tracing::info!("TOD timeFraction pinned at {} (recorded at the start save)", f32::from_bits(frac));
        return Phase::Pinned(f32::from_bits(frac));
    }
    if !clocks.frames.is_empty() {
        return by_frames(world, c).map_or(Phase::Unpinned, Phase::Pinned);
    }
    if clocks.tod_t.is_empty() {
        return Phase::Unpinned;
    }
    let Some(start) = crate::animal::puppet::clock_start(world) else { return Phase::Wait };
    by_time(world, c, start.as_secs_f64()).map_or(Phase::Unpinned, |(u, stalls)| Phase::HeadStart(u, stalls))
}

/// The clock as loaded, pinned, then the frames run while the pin waited.
pub fn apply(c: &mut TodClock, phase: Phase, length: Option<f32>) {
    match phase {
        Phase::Wait => return,
        Phase::Unpinned => {}
        Phase::Pinned(f) => {
            c.fraction = f;
            c.loaded.iter_mut().for_each(|l| l.fraction = f);
        }
        Phase::HeadStart(u, stalls) => {
            c.stalls = stalls.into();
            if let (Some(l), Some(length)) = (c.loaded.as_deref(), length) {
                let mut r = l.clone();
                if u >= 0.0 {
                    let steps = (u / f64::from(STEP)).floor();
                    (0..steps as u32).for_each(|_| _ = r.frame(STEP, length)); // as-ok: our phase search
                    r.fraction = (u - steps * f64::from(STEP)) as f32;
                } else {
                    r.hold = -u as f32;
                    c.save_lead = r.hold;
                }
                for &dt in &c.waited {
                    r.advance(dt, length);
                }
                (c.cycle, c.fraction, c.hold) = (r.cycle, r.fraction, r.hold);
            }
        }
    }
    c.phased = true;
    c.waited.clear();
}

/// The live clock's end-save dateTime. A late head start is vanilla's save delay (preroll counts
/// it as load gap); its end save runs as late after the mark, so the clock is run on by as much.
pub fn led(c: &TodClock, length: Option<f32>) -> i64 {
    let Some(length) = length.filter(|_| c.save_lead > 0.0) else { return c.binary() };
    let mut r = c.clone();
    r.advance(c.save_lead, length);
    r.binary()
}

fn by_frames(world: &World, c: &TodClock) -> Option<f32> {
    let clocks = &world.get_resource::<SpawnPins>()?.clocks;
    let start = frame_index(world, world.get_resource::<crate::persist::clocks::LoadedAt>()?.time)?;
    let samples: Vec<(usize, i64)> = clocks.tod.iter().map(|&(k, v)| (k as usize, v)).filter(|&(k, _)| k >= start + SLACK).collect();
    if samples.is_empty() {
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
    let scored: Vec<(f32, usize)> = (0..PHASES).map(|i| (i as f32 * step, score(i as f32 * step))).collect();
    let n = scored.iter().map(|s| s.1).max()?;
    let agree: Vec<f32> = scored.iter().filter(|s| s.1 == n).map(|s| s.0).collect();
    let span = |v: &[f32]| format!("[{:.5}, {:.5}] ({} of {PHASES})", v.first().copied().unwrap_or(0.0), v.last().copied().unwrap_or(0.0), v.len());
    tracing::info!("TOD timeFraction: dateTime agrees on {} ({n} of {} samples)", span(&agree), samples.len());
    let kept = narrow_by_steps(&clocks.tod_steps, &dts, start, base, length, &agree);
    // Gotcha: the lowest agreeing phase, not the run's middle (measured worse on 4 of 6 entries).
    let best = *kept.first()?;
    tracing::info!("TOD timeFraction pinned at {best} of {}", span(&kept));
    Some(best)
}

/// The phases of `agree` most `tod_steps` pairs agree with: the ToD steps the clock takes between
/// the pair's frames equal the steps its temperatures moved. `agree` itself without pairs.
fn narrow_by_steps(pairs: &[(u32, u32, i32)], dts: &[f32], start: usize, base: &TodClock, length: f32, agree: &[f32]) -> Vec<f32> {
    let pairs: Vec<(usize, usize, i32)> =
        pairs.iter().map(|&(a, b, n)| (a as usize, b as usize, n)).filter(|&(a, b, _)| a >= start && b < dts.len()).collect();
    let Some(last) = pairs.iter().map(|p| p.1).max() else {
        tracing::info!("TOD timeFraction: no probed inventory temperature steps, lowest dateTime phase");
        return agree.to_vec();
    };
    let steps_at = |f: f32| {
        let mut r = base.clone();
        r.fraction = f;
        let mut steps = Vec::with_capacity(last + 1 - start);
        let mut count = 0i32;
        for &dt in &dts[start..=last] {
            let before = r.fraction + dt;
            r.frame(dt, length);
            count += ((before - r.fraction) / STEP).round() as i32; // as-ok: our phase search
            steps.push(count);
        }
        steps
    };
    let score = |f: f32| {
        let s = steps_at(f);
        pairs.iter().filter(|&&(a, b, n)| s[b - start] - s[a - start] == n).count()
    };
    let scored: Vec<(f32, usize)> = agree.iter().map(|&f| (f, score(f))).collect();
    let best = scored.iter().map(|s| s.1).max().unwrap_or(0);
    tracing::info!("TOD timeFraction: {best} of {} probed inventory temperature steps agree", pairs.len());
    scored.into_iter().filter(|s| s.1 == best).map(|s| s.0).collect()
}

/// The head start `u` most samples agree on: a sample networked after `n` steps from the load,
/// sent `e` s after it on the sim clock (`origin` + pins' time − LATENCY), needs
/// `n·STEP ≤ u + e < (n + 1)·STEP`. The middle of the best overlap. TOD_Time runs on `Time.deltaTime`,
/// which loses vanilla's stalls: `e` drops each sample's stall time since the first (`stalls`).
fn by_time(world: &World, c: &TodClock, origin: f64) -> Option<(f64, Vec<(f64, f32)>)> {
    let clocks = &world.get_resource::<SpawnPins>()?.clocks;
    let loaded = f64::from(world.get_resource::<crate::persist::clocks::LoadedAt>()?.time);
    let length = day_length(world, c.day_length)?;
    // TODO(exact): a sub-maximumDeltaTime skew rise (read jitter or a real loss: samples can't tell) moves the fit; inv2-sash-s28 end dateTime
    let lost = stalls(&clocks.tod_t, &clocks.engine_times, clocks.frame_origin.is_some());
    let samples: Vec<(f64, i64)> = clocks
        .tod_t
        .iter()
        .zip(&lost)
        .map(|(&(t, v), &l)| (origin + t - LATENCY - loaded - l, v))
        .filter(|&(e, _)| e > 0.0)
        .collect();
    let end = samples.last()?.0 + 2.0;
    let mut r = c.loaded.as_deref()?.clone();
    r.fraction = 0.0;
    let mut steps: HashMap<i64, f64> = HashMap::from([(r.binary(), 0.0)]);
    for n in 1..=(end / f64::from(STEP)) as u32 { // as-ok: our phase search
        r.frame(STEP, length);
        steps.entry(r.binary()).or_insert(f64::from(n));
    }
    let step = f64::from(STEP);
    let mut edges: Vec<(f64, i32)> = samples
        .iter()
        .filter_map(|&(e, v)| steps.get(&v).map(|&n| (n * step - e, (n + 1.0) * step - e)))
        .flat_map(|(lo, hi)| [(lo, 1), (hi, -1)])
        .collect();
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let (mut depth, mut best, mut at) = (0, 0, None);
    for (i, &(x, d)) in edges.iter().enumerate() {
        depth += d;
        if depth > best {
            best = depth;
            at = edges.get(i + 1).map(|&(next, _)| (x, next));
        }
    }
    let (lo, hi) = at?;
    let u = (lo + hi) / 2.0;
    tracing::info!(
        "TOD timeFraction pinned by send time: head start {u:.4} s in [{lo:.4}, {hi:.4}) ({best} of {} networked dateTime samples agree, {:.3} s of stalls)",
        samples.len(),
        lost.last().copied().unwrap_or(0.0)
    );
    let held = clocks
        .tod_t
        .iter()
        .skip(1)
        .zip(lost.windows(2))
        .map(|(&(t, _), w)| (origin + t - LATENCY, (w[1] - w[0]) as f32)) // as-ok: a hold in frame seconds
        .filter(|s| s.1 > 0.0)
        .collect();
    Some((u, held))
}

/// Per sample, `Time.time` vanilla lost to stalls since the first (`realtimeSinceStartup − Time.time` of its
/// EnvSync snapshot, `engine_times`); zeros when the two lists don't pair one to one, or on a capture with `tt`
/// records (`warped`: `frame_origin` set), whose send times the replay already warped onto `Time.time`.
fn stalls(tod_t: &[(f64, i64)], engine_times: &[(u32, u32)], warped: bool) -> Vec<f64> {
    if warped || engine_times.len() != tod_t.len() {
        return vec![0.0; tod_t.len()];
    }
    let skew: Vec<f64> = engine_times.iter().map(|&(t, r)| f64::from(f32::from_bits(r)) - f64::from(f32::from_bits(t))).collect();
    // TODO(exact): the snapshot's place in its frame jitters the skew by ms; a running max keeps holds ≥ 0 and the fit consistent
    let first = skew.first().copied().unwrap_or(0.0);
    skew.iter().scan(0.0f64, |m, s| { *m = m.max(s - first); Some(*m) }).collect()
}
