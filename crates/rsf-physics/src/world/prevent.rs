//! The map's Prevent_Building colliders (monument no-build volumes, mostly triggers): only
//! overlaps that collide with triggers read this list (`DeployVolume`'s,
//! `QueryTriggerInteraction.Collide`); the solid ones are in the world as well.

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
    /// Sets the Prevent_Building colliders, each with its monument name ("" for none).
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

    /// The Prevent_Building colliders `volume` overlaps, lowest index first: each one's monument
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
