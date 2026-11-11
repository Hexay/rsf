//! The collider a corpse gets at runtime: placebake `--corpses-out` (`corpses.json` beside
//! `combat.json`, docs/server/COMBAT.md § Corpses).

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use rsf_physics::layers::Layer;
use rsf_physics::{Collider, Geom, Obb, Owner, Quat, Vec3, v3};
use serde_json::Value;

use super::data::CombatData;
use crate::entity::Networkable;
use crate::entity::colliders::EntityColliders;

/// A corpse prefab's runtime `BoxCollider`, in its root's space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CorpseBox {
    pub center: Vec3,
    pub half: Vec3,
    pub layer: Layer,
}

fn xyz(v: &Value) -> Option<Vec3> {
    let f = |k| v.get(k).and_then(Value::as_f64).map(|x| x as f32);
    Some(v3(f("x")?, f("y")?, f("z")?))
}

/// port: BaseCorpse.SetupRigidBody — a root without a collider gets a BoxCollider of the ragdoll's
/// `primaryBody` box: `size × 2` (so the half extents are the source's size), the same centre.
#[crate::probe::hit]
pub fn parse(json: &str) -> Result<HashMap<u32, CorpseBox>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut out = HashMap::new();
    for p in v["prefabs"].as_array().into_iter().flatten() {
        let (Some(id), Some(b)) = (p["prefabID"].as_u64(), p.get("primaryBox")) else {
            continue;
        };
        if p["hasCollider"].as_bool().unwrap_or(false) {
            continue;
        }
        let (Some(center), Some(size)) = (xyz(&b["m_Center"]), xyz(&b["m_Size"])) else {
            continue;
        };
        let layer = p["layer"].as_u64().unwrap_or(9) as Layer;
        out.insert(id as u32, CorpseBox { center, half: size, layer });
    }
    Ok(out)
}

/// Corpses restored from the save before the combat data was in the world get their box now.
pub fn add_to_restored(world: &mut World) {
    let Some(data) = world.get_resource::<CombatData>() else { return };
    let ids: HashSet<u32> = data.corpses.keys().copied().collect();
    let todo: Vec<Entity> = world
        .query_filtered::<(Entity, &Networkable), Without<EntityColliders>>()
        .iter(world)
        .filter(|(_, n)| ids.contains(&n.prefab_id))
        .map(|(e, _)| e)
        .collect();
    for e in todo {
        crate::entity::colliders::add_colliders(world, e);
    }
}

impl CorpseBox {
    pub fn collider(&self, at: Vec3, rotation: Quat, owner: Owner) -> Collider {
        Collider {
            geom: Geom::Box(Obb {
                center: at + rotation.rotate(self.center),
                rotation,
                half: self.half,
            }),
            layer: self.layer,
            owner,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_box_doubles_and_skips_rooted_colliders() {
        let json = r#"{"prefabs": [
            {"prefabID": 1, "layer": 9, "hasCollider": false,
             "primaryBox": {"m_Center": {"x": 0.0, "y": 0.02, "z": 0.0}, "m_Size": {"x": 0.1, "y": 0.15, "z": 0.4}}},
            {"prefabID": 2, "layer": 9, "hasCollider": true,
             "primaryBox": {"m_Center": {"x": 0.0, "y": 0.0, "z": 0.0}, "m_Size": {"x": 1.0, "y": 1.0, "z": 1.0}}},
            {"prefabID": 3, "layer": 9, "hasCollider": false, "primaryBox": null}]}"#;
        let m = parse(json).unwrap();
        assert_eq!(m.len(), 1);
        let b = m[&1];
        assert_eq!((b.half, b.layer), (v3(0.1, 0.15, 0.4), 9), "size × 2, halved");
        let c = b.collider(v3(1.0, 2.0, 3.0), Quat::IDENTITY, 7);
        let Geom::Box(o) = c.geom else { panic!("box") };
        assert_eq!((o.center, c.owner), (v3(1.0, 2.02, 3.0), 7));
    }
}
