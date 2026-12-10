//! A gun prefab's definition: its fields (truth `ballista_fields`) and node chain (truth
//! `ballista_nodes`), built once per prefab and shared by its guns.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;

use crate::truth::Prefabs;
use crate::truth::ballista_fields::GunFields;
use crate::truth::ballista_nodes::BallistaNodes;

#[derive(Debug, Clone)]
pub struct Def {
    pub fields: GunFields,
    pub nodes: BallistaNodes,
    pub yaw: usize,
    pub pitch: usize,
    pub mount_anchor: usize,
    pub left_ground: usize,
    pub right_ground: usize,
    /// `magazine.ammoType`'s item id (0: none).
    pub ammo_type: i32,
}

/// Prefab id → its definition (`None`: not a gun, or its node data is incomplete).
#[derive(Resource, Default)]
pub struct GunDefs(HashMap<u32, Option<Arc<Def>>>);

/// The definition of `prefab`, built on first use.
pub fn get(world: &mut World, prefab: u32) -> Option<Arc<Def>> {
    if let Some(d) = world.get_resource::<GunDefs>().and_then(|d| d.0.get(&prefab)) {
        return d.clone();
    }
    let def = build(world, prefab).map(Arc::new);
    world.get_resource_or_init::<GunDefs>().0.insert(prefab, def.clone());
    def
}

fn build(world: &World, prefab: u32) -> Option<Def> {
    let info = world.resource::<Prefabs>().get(prefab)?;
    let fields = info.fields.vehicle.as_ref()?.gun.clone()?;
    let nodes = info.components.ballista.clone()?;
    let ammo_type = fields
        .magazine
        .ammo_type
        .as_deref()
        .and_then(|s| world.resource::<crate::truth::ItemDefinitions>().by_name(s))
        .map_or(0, |d| d.itemid);
    Some(Def {
        yaw: nodes.yaw?,
        pitch: nodes.pitch?,
        mount_anchor: nodes.mount_anchor?,
        left_ground: nodes.left_ground_check?,
        right_ground: nodes.right_ground_check?,
        ammo_type,
        fields,
        nodes,
    })
}
