//! Pins matched to our events by time (the pins' clock, `populate::pinned::clock`) and place,
//! read off a recording's stream (tools/replay `pins.rs`): `lookups`, each impact particle and
//! decal vanilla sent (`EffectDictionary.LookupEffect`'s roll of the variant); `despawns`, each
//! runtime entity vanilla spawned and later destroyed, with its lifetime (an `Invoke` timer run on
//! vanilla's game clock, which falls behind the wall clock in a hitch).

use std::collections::VecDeque;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct LookupPin {
    /// Seconds on the pins' clock.
    pub at: f64,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DespawnPin {
    pub prefab: u32,
    pub pos: [f32; 3],
    /// Spawn time on the pins' clock.
    pub at: f64,
    /// Seconds from spawn to destroy.
    pub life: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StreamPins {
    #[serde(default)]
    lookups: VecDeque<LookupPin>,
    #[serde(default)]
    despawns: Vec<DespawnPin>,
}

/// How far (seconds) a recorded spawn may lie from ours.
const DESPAWN_WINDOW: f64 = 1.0;
/// How far (metres) a recorded spawn may lie from ours.
const DESPAWN_RANGE: f32 = 1.0;

impl StreamPins {
    /// The recorded effect nearest `t` (within `window` seconds) among `options`, consumed; ones
    /// older than the window are dropped.
    pub fn take_lookup(&mut self, t: f64, window: f64, options: &[String]) -> Option<String> {
        while self.lookups.front().is_some_and(|d| d.at < t - window) {
            self.lookups.pop_front();
        }
        let i = self
            .lookups
            .iter()
            .enumerate()
            .take_while(|(_, d)| d.at <= t + window)
            .filter(|(_, d)| options.contains(&d.name))
            .min_by(|a, b| (a.1.at - t).abs().total_cmp(&(b.1.at - t).abs()))?
            .0;
        self.lookups.remove(i).map(|d| d.name)
    }

    /// The recorded lifetime of the `prefab` spawned nearest `pos` around `t`, consumed. Only a
    /// lifetime of at least `nominal` counts: the game clock only falls behind, and a shorter one
    /// ended some other way.
    pub fn take_despawn(&mut self, prefab: u32, pos: [f32; 3], t: f64, nominal: f32) -> Option<f32> {
        let dist = |p: &DespawnPin| {
            let d = [0, 1, 2].map(|i| p.pos[i] - pos[i]);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        };
        let i = self
            .despawns
            .iter()
            .enumerate()
            .filter(|(_, p)| p.prefab == prefab && (p.at - t).abs() <= DESPAWN_WINDOW && dist(p) <= DESPAWN_RANGE)
            .min_by(|a, b| dist(a.1).total_cmp(&dist(b.1)))?
            .0;
        let p = self.despawns.swap_remove(i);
        (p.life as f32 >= nominal - 0.05).then_some(p.life as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pins() -> StreamPins {
        serde_json::from_str(
            r#"{"lookups":[{"at":1.0,"name":"a"},{"at":1.05,"name":"b"},{"at":3.0,"name":"a"}],
                "despawns":[{"prefab":7,"pos":[0,0,0],"at":10.0,"life":32.0},
                            {"prefab":7,"pos":[5,0,0],"at":10.0,"life":0.01}]}"#,
        )
        .unwrap_or_default()
    }

    #[test]
    fn a_lookup_takes_the_nearest_matching_effect_in_its_window() {
        let mut p = pins();
        let opts = ["a".to_string(), "c".to_string()];
        assert_eq!(p.take_lookup(1.04, 0.1, &opts).as_deref(), Some("a"));
        assert_eq!(p.take_lookup(1.04, 0.1, &opts), None, "b is no option, the next a is out of the window");
        assert_eq!(p.take_lookup(3.0, 0.1, &["b".to_string(), "a".to_string()]).as_deref(), Some("a"));
    }

    #[test]
    fn a_despawn_pin_only_lengthens_the_nominal_timer() {
        let mut p = pins();
        assert_eq!(p.take_despawn(7, [0.3, 0.0, 0.0], 10.2, 30.0), Some(32.0));
        assert_eq!(p.take_despawn(7, [5.0, 0.0, 0.0], 10.0, 30.0), None, "died early some other way");
        assert_eq!(p.take_despawn(7, [0.0, 0.0, 0.0], 10.0, 30.0), None, "consumed");
    }
}
