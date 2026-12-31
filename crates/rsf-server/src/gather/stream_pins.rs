//! Pins matched to our events by time (the pins' clock, `populate::pinned::clock`) and place,
//! read off a recording's stream (tools/replay `pins.rs`): `lookups`, each impact particle and
//! decal vanilla sent (`EffectDictionary.LookupEffect`'s roll of the variant); `despawns`, each
//! runtime entity vanilla spawned and later destroyed, with its lifetime (an `Invoke` timer run on
//! vanilla's game clock, which falls behind the wall clock in a hitch); `impacts`, each dropped
//! item's `PhysImpact` signals (its rigidbody's tumbles, bounces and pile-ups; `item_physics`).

use std::collections::VecDeque;

use rsf_proto::generated::protobuf::PlayerLifeStory;
use rsf_proto::{Limits, Message};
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

/// One `SpawnEntityAt` of the deep sea's opening: the outcome of its shuffle, scatter and yaw draws.
#[derive(Debug, Clone, Deserialize)]
pub struct ContentPin {
    pub uid: u64,
    pub prefab: u32,
    pub pos: [f32; 3],
    pub yaw: f32,
}

/// A physics entity the recording spawned and the `PhysImpact` signals it sent.
#[derive(Debug, Clone, Deserialize)]
pub struct ImpactPin {
    /// The recording's uid (`merges` name the body by it).
    #[serde(default)]
    pub uid: u64,
    pub prefab: u32,
    /// A dropped item's `itemid` (0: unknown).
    #[serde(default)]
    pub itemid: i32,
    pub pos: [f32; 3],
    /// Spawn time on the pins' clock.
    pub at: f64,
    /// (time on the pins' clock, the signal's argument).
    pub signals: Vec<(f64, String)>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StreamPins {
    /// What the recording's `GenerateContentAsync` spawned (floating cities, islands, ghost ships), by uid.
    #[serde(default)]
    deep_sea: Vec<ContentPin>,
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
    /// Per userid (string key), that story's `PlayerLifeStory` proto as hex (vanilla's death
    /// screen showed it).
    #[serde(default)]
    previous_life_stories: std::collections::HashMap<String, String>,
    /// Saved entities whose despawn timer ran out in the recording (`populate::saved_timers`).
    #[serde(default)]
    pub saved_despawns: Vec<SavedDespawnPin>,
    /// Saved constructions whose demolish (`flag` 0x100) or rotate (0x80) window closed in the
    /// recording (`populate::pinned`).
    #[serde(default)]
    pub window_closes: Vec<WindowClosePin>,
    /// The recording's dropped-item merges, in time order (`item_physics::merge`).
    #[serde(default)]
    merges: VecDeque<MergePin>,
    /// The recording's dropped items', bags' and corpses' poses (`item_physics::track`).
    #[serde(default)]
    pub item_tracks: Vec<crate::item_physics::track::TrackPin>,
    /// Recorded net ids (`entity::id_pins`).
    #[serde(flatten)]
    pub ids: crate::entity::id_pins::IdPins,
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

/// A saved construction's placement window flag going off at `at` on the pins' clock.
#[derive(Debug, Clone, Deserialize)]
pub struct WindowClosePin {
    pub uid: u64,
    pub flag: i32,
    pub at: f64,
}

/// How far (seconds) a recorded impact body's spawn may lie from ours.
const IMPACT_WINDOW: f64 = 0.5;
/// How far (metres) a recorded impact body's spawn may lie from ours.
const IMPACT_RANGE: f32 = 1.0;
/// The same for a spill's item: twice its scatter (`ItemCrafter.CancelTask`: `Random.value` down
/// + `insideUnitSphere`, up to 2 m each side).
const SCATTER_RANGE: f32 = 4.0;
/// Recorded spawns this close in time are one burst.
const IMPACT_BURST: f64 = 0.05;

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

    /// The pinned life story of a user that `died_before`, when the recording showed it.
    pub fn previous_life_story(&self, userid: u64) -> Option<PlayerLifeStory> {
        let hex = self.previous_life_stories.get(&userid.to_string())?;
        let bytes: Option<Vec<u8>> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
            .collect();
        PlayerLifeStory::decode(&bytes?, Limits::NONE).ok()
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

    /// The recording's next deep sea content among `refs`, consumed.
    pub fn take_content(&mut self, refs: &[u32]) -> Option<ContentPin> {
        let i = self.deep_sea.iter().position(|p| refs.contains(&p.prefab))?;
        Some(self.deep_sea.remove(i))
    }

    /// The recorded merges due by `t`, consumed.
    pub fn take_merges(&mut self, t: f64) -> Vec<MergePin> {
        let n = self.merges.iter().take_while(|m| m.at <= t).count();
        self.merges.drain(..n).collect()
    }

    /// The recorded `prefab` body spawned nearest `t` near `pos`, consumed, and whether it matched
    /// as a spill's scattered item; `None` when none matches. In order: one within 1 m holding the
    /// same item (or an unknown one); one of a spill (a refund's items spawned in one frame,
    /// scattered by an unrecorded `insideUnitSphere`) holding the same item within
    /// `SCATTER_RANGE`; any within 1 m (an inventory drift drops another item in the same throw).
    /// Within a rank, the earliest of a burst first: ours spawn in vanilla's order.
    pub fn take_impacts(&mut self, prefab: u32, itemid: i32, pos: [f32; 3], t: f64) -> Option<(ImpactPin, bool)> {
        let impacts = &mut self.impacts;
        let rank = |p: &ImpactPin| {
            let (d, same) = (distance(p.pos, pos), itemid != 0 && p.itemid == itemid);
            if p.prefab != prefab || (p.at - t).abs() > IMPACT_WINDOW {
                None
            } else if d <= IMPACT_RANGE && (same || p.itemid == 0 || itemid == 0) {
                Some(0)
            } else if same && d <= SCATTER_RANGE {
                Some(1)
            } else {
                (d <= IMPACT_RANGE).then_some(2)
            }
        };
        let key = |p: &ImpactPin| rank(p).map(|r| (r, ((p.at - t).abs() / IMPACT_BURST).floor() as i64, p.at)); // as-ok: our pin matching
        let (i, (r, ..)) = impacts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| key(p).map(|k| (i, k)))
            .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))?;
        Some((impacts.remove(i), r == 1))
    }
}
