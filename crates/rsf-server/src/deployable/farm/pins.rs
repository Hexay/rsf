//! A replay's farm animal pins (`rsf.pins` `chicken_ticks`, tools/replay chicken_ticks.rs): the
//! phase of a restored `FarmableAnimal`'s 1 s tick and health check, fitted to its snapshots'
//! hunger — docs/server/FARMING.md § Pins.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use serde::Deserialize;

/// A snapshot further than this after the grid went out after a frame without a tick.
const TICK_FRAME: f64 = 0.05;
const HUNGER: usize = 2;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct ChickenPins {
    /// Animal uid (string keys) → `[t, health, hunger, thirst, love, sunlight]`, pins' clock.
    #[serde(default)]
    chicken_ticks: HashMap<String, Vec<[f64; 6]>>,
}

/// The tick grid's origin and the first health check's tick (pins' clock), from the stat in
/// `col` decaying at `per_second`, until it first rises (eating, petting) or stays flat.
pub(super) fn grid(snaps: &[[f64; 6]], col: usize, per_second: f64) -> Option<(f64, Option<f64>)> {
    let first = snaps.first()?[col];
    let mut prev = first;
    let mut at: Vec<(f64, f64)> = Vec::new();
    for s in &snaps[1..] {
        if s[col] > prev || per_second <= 0.0 {
            break;
        }
        prev = s[col];
        if s[col] < first {
            at.push((s[0], s[0] - (first - s[col]) / per_second));
        }
    }
    let origin = at.iter().map(|a| a.1).min_by(f64::total_cmp)?;
    let health = at.iter().find(|a| a.1 - origin < TICK_FRAME).map(|a| origin + (a.0 - origin).round());
    Some((origin, health))
}

/// `e`'s recorded snapshots, when pinned.
pub(super) fn snapshots(world: &World, e: Entity) -> Option<Vec<[f64; 6]>> {
    let id = world.get::<crate::entity::Networkable>(e)?.id.0;
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    pins.chickens.chicken_ticks.get(&id.to_string()).filter(|s| s.len() > 1).cloned()
}

/// When the pins' clock starts (`populate::pinned`): each restored animal's tick moves onto the
/// recording.
pub fn phase_restored(world: &mut World) {
    let Some(clock) = crate::populate::pinned::clock(world) else { return };
    let offset = f64::from(crate::deployable::ctx::now(world)) - clock;
    for (e, snaps, per_second) in super::animal::restored(world) {
        let Some((origin, health)) = grid(&snaps, HUNGER, per_second) else { continue };
        super::animal::rephase(world, e, (origin + offset) as f32, health.map(|h| (h + offset) as f32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_origin_is_the_earliest_tick_and_the_check_its_first_tick_frame() {
        let rate = 5.0 / 3600.0;
        let row = |t: f64, ticks: f64| [t, 100.0, 99.0 - ticks * rate, 0.0, 0.0, 0.0];
        let snaps = [row(0.3, 0.0), row(3.5, 3.0), row(6.01, 6.0), row(17.01, 17.0), row(20.4, 20.0)];
        let (origin, health) = grid(&snaps, 2, rate).unwrap();
        assert!((origin - 0.01).abs() < 1e-6, "{origin}");
        assert!(health.is_some_and(|h| (h - 6.01).abs() < 1e-6), "{health:?}");
    }

    #[test]
    fn a_rise_ends_the_fit_and_no_decay_gives_none() {
        let rate = 1.0;
        let snaps = [[0.0, 0.0, 50.0, 0.0, 0.0, 0.0], [1.0, 0.0, 60.0, 0.0, 0.0, 0.0], [2.0, 0.0, 40.0, 0.0, 0.0, 0.0]];
        assert_eq!(grid(&snaps, 2, rate), None);
    }
}
