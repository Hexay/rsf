//! The Bradley's data: truth bradley.json (tools/truth BradleyDump): BradleyAPC's declared fields
//! (initial values included), the local pose chains of the transforms it references, the entity
//! bounds, the body and the server gib pieces.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};
use serde_json::Value;

use crate::events::heli::data::{bits, chain_of, rot, vec};
use crate::math::unity::transform::Local;

#[derive(Resource, Debug, Clone, Default)]
pub struct BradleyData {
    fields: serde_json::Map<String, Value>,
    /// Transform name → (name, local) chain under the root (root's child first).
    chains: HashMap<String, Vec<(String, Local)>>,
    pub extents: PVec3,
    pub center: PVec3,
    pub mass: f32,
    /// The server gib pieces' local poses.
    pub gibs: Vec<crate::events::heli::wreck::GibPose>,
    pub crew: super::scientists::CrewData,
}

impl BradleyData {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let fields = v.get("bradley").and_then(Value::as_object).cloned().ok_or("no bradley")?;
        let named = |c: &Value| {
            let names = c.as_array().into_iter().flatten().map(|n| n.get("name").and_then(Value::as_str).unwrap_or_default().to_string());
            names.zip(chain_of(c)).collect::<Vec<_>>()
        };
        let chains = v.get("transforms").and_then(Value::as_object).into_iter().flatten().map(|(k, c)| (k.clone(), named(c))).collect();
        let b = |k: &str| v.get("bounds").and_then(|b| b.get(k)).and_then(vec).unwrap_or(PVec3::ZERO);
        Ok(Self {
            fields,
            chains,
            extents: b("extents"),
            center: b("center"),
            mass: v.get("body").and_then(|b| b.get("mass")).and_then(bits).unwrap_or(3500.0),
            crew: super::scientists::CrewData::parse(&v),
            gibs: v.get("gibs").and_then(Value::as_array).into_iter().flatten().filter_map(|g| Some((vec(g.get("position")?)?, rot(g.get("rotation")?)?, crate::events::heli::wreck::gib_name(g)))).collect(),
        })
    }

    pub fn f(&self, name: &str, default: f32) -> f32 {
        self.fields.get(name).and_then(bits).unwrap_or(default)
    }

    pub fn i(&self, name: &str, default: i32) -> i32 {
        self.fields.get(name).and_then(Value::as_i64).map_or(default, |x| x as i32)
    }

    pub fn b(&self, name: &str, default: bool) -> bool {
        self.fields.get(name).and_then(Value::as_bool).unwrap_or(default)
    }

    pub fn v(&self, name: &str) -> PVec3 {
        self.fields.get(name).and_then(vec).unwrap_or(v3(0.0, 0.0, 1.0))
    }

    pub fn s(&self, name: &str) -> String {
        self.fields.get(name).and_then(Value::as_str).unwrap_or_default().to_string()
    }

    /// The chain of the transform a field references (`mainTurret` → `turret`'s chain).
    pub fn chain(&self, field: &str) -> &[(String, Local)] {
        self.fields.get(field).and_then(Value::as_str).and_then(|n| self.chains.get(n)).map_or(&[], Vec::as_slice)
    }

    /// The transform name a field references.
    pub fn name(&self, field: &str) -> &str {
        self.fields.get(field).and_then(Value::as_str).unwrap_or_default()
    }
}

/// Startup: `<truth>/bradley.json` (none: defaults, no turret chains).
pub fn install(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("bradley.json");
    let data = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| BradleyData::from_json(&t)).unwrap_or_else(|e| {
        tracing::debug!("bradley: {}: {e}", path.display());
        BradleyData::default()
    });
    world.insert_resource(data);
}
