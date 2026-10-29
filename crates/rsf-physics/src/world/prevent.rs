//! The map's Prevent_Building triggers (monument no-build volumes): triggers, so only overlaps
//! that collide with triggers see them (`DeployVolume`'s, `QueryTriggerInteraction.Collide`).

use super::PhysicsWorld;
use crate::bvh::Bvh;
use crate::math::Aabb;
use crate::shape::{Collider, Volume};

#[derive(Default)]
pub(super) struct PreventVolumes {
    volumes: Vec<Collider>,
    monuments: Vec<String>,
    bvh: Option<Bvh>,
}

impl PhysicsWorld {
    /// Sets the Prevent_Building triggers, each with its monument name ("" for none).
    pub fn set_prevent_building(&mut self, volumes: Vec<(Collider, String)>) {
        let (volumes, monuments): (Vec<Collider>, Vec<String>) = volumes.into_iter().unzip();
        let boxes: Vec<Aabb> = volumes.iter().map(|c| c.geom.aabb()).collect();
        self.prevent = PreventVolumes {
            bvh: (!boxes.is_empty()).then(|| Bvh::build(&boxes, 0.0)),
            volumes,
            monuments,
        };
    }

    pub fn prevent_building_count(&self) -> usize {
        self.prevent.volumes.len()
    }

    /// The Prevent_Building triggers `volume` overlaps, lowest index first: each one's monument
    /// name ("" for none).
    pub fn prevent_building(&self, volume: &Volume) -> Vec<&str> {
        let p = &self.prevent;
        let Some(bvh) = &p.bvh else {
            return Vec::new();
        };
        let mut hits = Vec::new();
        bvh.query(&volume.aabb(), |i| {
            if p.volumes[i as usize].geom.overlaps(volume) {
                hits.push(i as usize);
            }
        });
        hits.sort_unstable();
        hits.into_iter().map(|i| p.monuments[i].as_str()).collect()
    }
}
