//! `ProtectionProperties` (protection.json) by asset name.

use std::collections::HashMap;

use bevy_ecs::prelude::Resource;
use serde::Deserialize;

use super::fields::{DAMAGE_TYPES, damage_type};
use crate::Error;

/// `ProtectionProperties.amounts`, indexed by `DamageType`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Protection(pub [f32; DAMAGE_TYPES]);

impl Protection {
    /// port: ProtectionProperties.Scale(DamageTypeList,float) — each type × `1 - clamp(amount × 1, -1, 1)`.
    #[crate::probe::hit]
    pub fn scale(&self, damage: &mut [f32; DAMAGE_TYPES]) {
        for (d, a) in damage.iter_mut().zip(self.0) {
            *d *= 1.0 - a.clamp(-1.0, 1.0);
        }
    }
}

/// The amounts, and each asset's `density` (projectile `PenetrationResistance`).
#[derive(Resource, Debug, Clone, Default)]
pub struct Protections(HashMap<String, Protection>, HashMap<String, f32>);

#[derive(Deserialize)]
struct Raw {
    name: String,
    amounts: HashMap<String, f32>,
    #[serde(default = "unit_density")]
    density: f32,
}

/// `ProtectionProperties.density`'s initializer.
fn unit_density() -> f32 {
    1.0
}

impl Protections {
    /// The first asset of each name wins (the dump notes name collisions).
    pub fn from_json(json: &str) -> Result<Self, Error> {
        let raw: Vec<Raw> =
            serde_json::from_str(json).map_err(|e| format!("protection.json: {e}"))?;
        let mut map = HashMap::new();
        let mut density = HashMap::new();
        for r in raw {
            let mut p = [0.0; DAMAGE_TYPES];
            for (k, v) in r.amounts {
                if let Some(i) = damage_type(&k) {
                    p[i] = v;
                }
            }
            density.entry(r.name.clone()).or_insert(r.density);
            map.entry(r.name).or_insert(Protection(p));
        }
        Ok(Self(map, density))
    }

    pub fn get(&self, name: &str) -> Option<&Protection> {
        self.0.get(name)
    }

    /// `ProtectionProperties.density` of a known asset.
    pub fn density(&self, name: &str) -> Option<f32> {
        self.1.get(name).copied()
    }

    pub fn insert(&mut self, name: &str, p: Protection) {
        self.0.insert(name.to_owned(), p);
    }
}
