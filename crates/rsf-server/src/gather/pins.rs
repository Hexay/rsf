//! `rsf.pins <file>`: what a recording's server rolled with `UnityEngine.Random`, for a replay
//! (docs/net/REPLAY.md). `spots`: bonus-spot poses per owner in spawn order — ore hotspots and tree
//! X markers (OreResourceEntity.SpawnBonusSpot, TreeMarkerData.GetNearbyPoint). `world`: the
//! entities its spawn populations placed, with their net ids, which replace ours
//! (`populate::pinned`); `gone`: saved uids it had destroyed. A bare list is `spots` alone.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use bevy_ecs::prelude::Resource;
use serde::Deserialize;

use crate::math::Vec3;

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Pin {
    /// The ore node or tree the spot belongs to.
    pub node: u64,
    pub pos: [f32; 3],
    /// Euler degrees, as networked.
    pub rot: [f32; 3],
}

fn vec3(a: [f32; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

impl Pin {
    pub fn pose(&self) -> (Vec3, Vec3) {
        (vec3(self.pos), vec3(self.rot))
    }
}

/// A population-spawned entity of the recording, spawned with its net id.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct WorldPin {
    pub uid: u64,
    pub prefab: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// Seconds after the first player's FinishLoading; `None`: at startup.
    #[serde(default)]
    pub at: Option<f64>,
}

impl WorldPin {
    pub fn pose(&self) -> (Vec3, Vec3) {
        (vec3(self.pos), vec3(self.rot))
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum File {
    Spots(Vec<Pin>),
    Full {
        #[serde(default)]
        spots: Vec<Pin>,
        #[serde(default)]
        world: Vec<WorldPin>,
        #[serde(default)]
        gone: Vec<u64>,
    },
}

#[derive(Resource, Debug, Clone, Default)]
pub struct SpawnPins {
    spots: HashMap<u64, VecDeque<Pin>>,
    pub world: Vec<WorldPin>,
    pub gone: Vec<u64>,
}

impl SpawnPins {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file: File =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let (list, world, gone) = match file {
            File::Spots(s) => (s, Vec::new(), Vec::new()),
            File::Full { spots, world, gone } => (spots, world, gone),
        };
        let mut spots: HashMap<u64, VecDeque<Pin>> = HashMap::new();
        for p in list {
            spots.entry(p.node).or_default().push_back(p);
        }
        Ok(Self { spots, world, gone })
    }

    /// The next pinned spot of `node`, consumed.
    pub fn take(&mut self, node: u64) -> Option<Pin> {
        self.spots.get_mut(&node)?.pop_front()
    }

    /// The recording's world replaces the spawn populations' rolls.
    pub fn pins_world(&self) -> bool {
        !self.world.is_empty() || !self.gone.is_empty()
    }
}
