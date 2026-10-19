//! `rsf.pins <file>`: bonus-spot poses pinned from a recording, per owner in spawn order — ore
//! hotspots and tree X markers. Vanilla picks each next spot with `UnityEngine.Random`
//! (OreResourceEntity.SpawnBonusSpot, TreeMarkerData.GetNearbyPoint), which no port reproduces,
//! and a replayed client aims at vanilla's spots (docs/net/REPLAY.md).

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

impl Pin {
    pub fn pose(&self) -> (Vec3, Vec3) {
        let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
        (v(self.pos), v(self.rot))
    }
}

#[derive(Resource, Debug, Clone, Default)]
pub struct SpawnPins(HashMap<u64, VecDeque<Pin>>);

impl SpawnPins {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let list: Vec<Pin> =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut map: HashMap<u64, VecDeque<Pin>> = HashMap::new();
        for p in list {
            map.entry(p.node).or_default().push_back(p);
        }
        Ok(Self(map))
    }

    /// The next pinned spot of `node`, consumed.
    pub fn take(&mut self, node: u64) -> Option<Pin> {
        self.0.get_mut(&node)?.pop_front()
    }
}
