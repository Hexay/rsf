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
    /// Non-zero: a world entity of this prefab to spawn at startup (a collectible vanilla's
    /// population placed and the recorded player picked up), not a bonus spot.
    #[serde(default)]
    pub prefab: u32,
}

impl Pin {
    pub fn pose(&self) -> (Vec3, Vec3) {
        let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
        (v(self.pos), v(self.rot))
    }
}

#[derive(Resource, Debug, Clone, Default)]
pub struct SpawnPins(HashMap<u64, VecDeque<Pin>>, Vec<Pin>);

impl SpawnPins {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let list: Vec<Pin> =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut map: HashMap<u64, VecDeque<Pin>> = HashMap::new();
        let mut world = Vec::new();
        for p in list {
            if p.prefab != 0 {
                world.push(p);
            } else {
                map.entry(p.node).or_default().push_back(p);
            }
        }
        Ok(Self(map, world))
    }

    /// Spawns the pinned world entities (populations' picks the recording needs), once.
    pub fn spawn_world_entities(world: &mut bevy_ecs::prelude::World) {
        let pins = std::mem::take(&mut world.resource_mut::<SpawnPins>().1);
        for p in pins {
            let (pos, rot) = p.pose();
            let one = Vec3::new(1.0, 1.0, 1.0);
            if let Some(e) = crate::entity::spawn::spawn_prefab(world, p.prefab, pos, rot, one) {
                crate::lifecycle::server_init(world, e);
            }
        }
    }

    /// The next pinned spot of `node`, consumed.
    pub fn take(&mut self, node: u64) -> Option<Pin> {
        self.0.get_mut(&node)?.pop_front()
    }
}
