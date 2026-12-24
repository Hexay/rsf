//! `NpcZone.zones` as boot leaves them (npczones.json × the map's prefab records, in record then hierarchy
//! order), and a scientist's `NpcZoneComponent`.
//! TODO(exact): a spawned entity's own zones (ghost ships) aren't listed; `Awake` order is assumed hierarchy order.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::sense::zone::{NpcZone, ZoneComponent};
use rsf_physics::math::lossy::lossy_scale;
use rsf_proto::generated::protobuf::PrefabData;
use rsf_unity::unity::transform::{Local, world_position, world_rotation};

use crate::npc::brain::NpcAi;
use crate::npc::brain::world_zones::root;
use crate::truth::npc_zones::{NpcZoneDef, NpcZones};

/// A scientist's zone and the list it indexes.
#[derive(Debug, Clone, Default)]
pub struct Kept {
    pub component: ZoneComponent,
    pub zones: Arc<[NpcZone]>,
}

impl Kept {
    /// port: Rust.Ai.Gen2.NpcZoneComponent.InitShared
    #[crate::probe::hit]
    pub(super) fn init_shared(world: &World, ai: &NpcAi, e: Entity) -> Self {
        let c = crate::entity::bounds::center_point(world, e);
        let mut component = ZoneComponent::default();
        component.init_shared(&ai.data.npc_zones, [c.x, c.y, c.z]);
        Self { component, zones: ai.data.npc_zones.clone() }
    }

    pub(super) fn is_point_inside(&self, p: [f32; 3]) -> bool {
        self.component.is_point_inside_zone(&self.zones, p)
    }
}

fn place(p: &PrefabData, z: &NpcZoneDef) -> NpcZone {
    let chain: Vec<Local> = std::iter::once(root(p)).chain(z.below_root.iter().copied()).collect();
    let (at, r) = (world_position(&chain), world_rotation(&chain));
    let s = lossy_scale(chain.iter().map(|l| (l.rotation, l.scale)), r);
    NpcZone {
        position: [at.x, at.y, at.z],
        rotation: [r.x, r.y, r.z, r.w],
        scale: [s.x, s.y, s.z],
        bounds_center: [z.center.x, z.center.y, z.center.z],
        bounds_size: [z.extents.x * 2.0, z.extents.y * 2.0, z.extents.z * 2.0],
    }
}

/// The world's zones.
pub fn build(prefabs: &[PrefabData], zones: &NpcZones) -> Vec<NpcZone> {
    prefabs.iter().flat_map(|p| zones.get(p.id).iter().map(move |z| place(p, z))).collect()
}
