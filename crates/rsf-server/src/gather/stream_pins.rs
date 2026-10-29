//! Pins matched to our events by time (the pins' clock, `populate::pinned::clock`) and place,
//! read off a recording's stream (tools/replay `pins.rs`): `lookups`, each impact particle and
//! decal vanilla sent (`EffectDictionary.LookupEffect`'s roll of the variant); `despawns`, each
//! runtime entity vanilla spawned and later destroyed, with its lifetime (an `Invoke` timer run on
//! vanilla's game clock, which falls behind the wall clock in a hitch); `impacts`, each dropped
//! item's `PhysImpact` signals (its rigidbody's tumbles, bounces and pile-ups; `item_physics`).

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

/// A physics entity the recording spawned and the `PhysImpact` signals it sent.
#[derive(Debug, Clone, Deserialize)]
pub struct ImpactPin {
    /// The recording's uid (`merges` name the body by it).
    #[serde(default)]
    pub uid: u64,
    pub prefab: u32,
    pub pos: [f32; 3],
    /// Spawn time on the pins' clock.
    pub at: f64,
    /// (time on the pins' clock, the signal's argument).
    pub signals: Vec<(f64, String)>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StreamPins {
    #[serde(default)]
    lookups: VecDeque<LookupPin>,
    #[serde(default)]
    despawns: Vec<DespawnPin>,
    #[serde(default)]
    impacts: Vec<ImpactPin>,
    /// Users the recording's server had a life story of (they died before it): a rejoin as a new
    /// player waits dead (`combat::persistence`).
    #[serde(default)]
    previous_lives: Vec<u64>,
    /// Saved entities whose despawn timer ran out in the recording (`populate::saved_timers`).
    #[serde(default)]
    pub saved_despawns: Vec<SavedDespawnPin>,
    /// The recording's dropped-item merges, in time order (`item_physics::merge`).
    #[serde(default)]
    merges: VecDeque<MergePin>,
}

/// `from` landed on `into` and joined its stack (`DroppedItem.OnDroppedOn`), at `at` on the pins'
/// clock. A fresh uid names an `impacts` body; any other a saved entity, whose uid ours keeps.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MergePin {
    pub at: f64,
    pub from: u64,
    pub into: u64,
    pub from_fresh: bool,
    pub into_fresh: bool,
}

/// A saved entity the recording destroyed with no client cause, at `at` on the pins' clock: its
/// despawn timer, armed before the save and not in it, ran out then.
#[derive(Debug, Clone, Deserialize)]
pub struct SavedDespawnPin {
    pub uid: u64,
    pub at: f64,
}

/// How far (seconds) a recorded impact body's spawn may lie from ours.
const IMPACT_WINDOW: f64 = 0.5;
/// How far (metres) a recorded impact body's spawn may lie from ours.
const IMPACT_RANGE: f32 = 1.0;

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [0, 1, 2].map(|i| a[i] - b[i]);
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// How far (seconds) a recorded spawn may lie from ours.
const DESPAWN_WINDOW: f64 = 1.0;
/// How far (metres) a recorded spawn may lie from ours.
const DESPAWN_RANGE: f32 = 1.0;

impl StreamPins {
    pub fn died_before(&self, userid: u64) -> bool {
        self.previous_lives.contains(&userid)
    }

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
        let dist = |p: &DespawnPin| distance(p.pos, pos);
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

    /// The recorded merges due by `t`, consumed.
    pub fn take_merges(&mut self, t: f64) -> Vec<MergePin> {
        let n = self.merges.iter().take_while(|m| m.at <= t).count();
        self.merges.drain(..n).collect()
    }

    /// The recorded uid and signals (maybe none) of the `prefab` body spawned nearest `t` within
    /// range of `pos`, consumed; `None` when no recorded body matches.
    pub fn take_impacts(&mut self, prefab: u32, pos: [f32; 3], t: f64) -> Option<(u64, Vec<(f64, String)>)> {
        let impacts = &mut self.impacts;
        let i = impacts
            .iter()
            .enumerate()
            .filter(|(_, p)| p.prefab == prefab && (p.at - t).abs() <= IMPACT_WINDOW && distance(p.pos, pos) <= IMPACT_RANGE)
            .min_by(|a, b| (a.1.at - t).abs().total_cmp(&(b.1.at - t).abs()))?
            .0;
        let p = impacts.swap_remove(i);
        Some((p.uid, p.signals))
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

    #[test]
    fn an_impact_pin_matches_the_spawn_nearest_in_time() {
        let mut p: StreamPins = serde_json::from_str(
            r#"{"impacts":[{"prefab":7,"pos":[0,0,0],"at":10.0,"signals":[[10.3,"0.34"]]},
                           {"prefab":7,"pos":[0.3,0,0],"at":10.3,"signals":[]}]}"#,
        )
        .unwrap();
        assert_eq!(p.take_impacts(7, [0.2, 0.0, 0.0], 10.25), Some((0, vec![])));
        assert_eq!(p.take_impacts(8, [0.0, 0.0, 0.0], 10.0), None, "other prefab");
        assert_eq!(p.take_impacts(7, [5.0, 0.0, 0.0], 10.0), None, "out of range");
        assert_eq!(p.take_impacts(7, [0.0, 0.0, 0.0], 10.01), Some((0, vec![(10.3, "0.34".to_string())])));
        assert_eq!(p.take_impacts(7, [0.0, 0.0, 0.0], 10.0), None, "consumed");
    }
}
