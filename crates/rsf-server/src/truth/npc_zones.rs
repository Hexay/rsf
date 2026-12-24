//! `npczones.json` (`rsf-assets-scan --npc-zones`): every prefab's own `NpcZone`s in hierarchy order;
//! `npc::sci2::zones` places a world prefab's.

use std::collections::HashMap;

use rsf_physics::{Vec3, quat, v3};
use rsf_unity::unity::transform::{Local, store};
use serde::Deserialize;

use crate::Error;

pub const FILE: &str = "npczones.json";

#[derive(Deserialize)]
struct Link {
    pos: [f32; 3],
    rot: [f32; 4],
    scale: [f32; 3],
    active: bool,
}

#[derive(Deserialize)]
struct Zone {
    /// The prefab's root first, the zone's own transform last.
    chain: Vec<Link>,
    center: [f32; 3],
    extents: [f32; 3],
}

#[derive(Deserialize)]
struct Prefab {
    #[serde(rename = "prefabID")]
    prefab_id: Option<u32>,
    zones: Vec<Zone>,
}

#[derive(Deserialize)]
struct Raw {
    prefabs: Vec<Prefab>,
}

/// One zone below its prefab's root.
#[derive(Debug, Clone, PartialEq)]
pub struct NpcZoneDef {
    pub below_root: Vec<Local>,
    pub center: Vec3,
    pub extents: Vec3,
}

/// By prefab id: the zones whose `Awake` runs once the prefab is placed.
#[derive(Debug, Clone, Default)]
pub struct NpcZones(HashMap<u32, Vec<NpcZoneDef>>);

fn vec([x, y, z]: [f32; 3]) -> Vec3 {
    v3(x, y, z)
}

fn local(l: &Link) -> Local {
    let [x, y, z, w] = l.rot;
    Local { position: vec(l.pos), rotation: store(quat(x, y, z, w)), scale: vec(l.scale) }
}

fn def(z: &Zone) -> Option<NpcZoneDef> {
    let below = z.chain.get(1..)?;
    let awake = below.iter().all(|l| l.active);
    awake.then(|| NpcZoneDef { below_root: below.iter().map(local).collect(), center: vec(z.center), extents: vec(z.extents) })
}

impl NpcZones {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let raw: Raw = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        let zones = raw.prefabs.iter().filter_map(|p| Some((p.prefab_id?, p.zones.iter().filter_map(def).collect())));
        Ok(Self(zones.collect()))
    }

    pub fn get(&self, prefab_id: u32) -> &[NpcZoneDef] {
        self.0.get(&prefab_id).map_or(&[], Vec::as_slice)
    }
}
