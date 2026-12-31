//! `BiomeVisuals`: one GameObject per biome (Arid, Temperate, Tundra, Arctic); at spawn the
//! instance keeps the one for the biome at the component's position and destroys the others. The
//! asset's active variant's colliders are ordinary library parts; the inactive variants' solids
//! live in the `.biom` sidecar (`codec_biome`), which older readers never open. A library without
//! one keeps every placement on the asset's choice. In memory the variant meshes follow the
//! library's own (`mesh_base`), so `Part::shape` indexes `ColliderLibrary::meshes` everywhere.

use std::collections::HashMap;
use std::sync::Arc;

use rsf_assets::Value;

use super::actors::{PhysMaterial, PlacedPart};
use super::destroy::Destroyed;
use super::{ColliderLibrary, Part, PartShape, Trs, place};
use crate::math::unity::normalize_on_store;
use crate::math::{Quat, Vec3};
use crate::mesh::TriMesh;
use crate::shape::Collider;

/// `BiomeVisuals`' variant fields, in `TerrainBiome` bit order 1, 2, 4, 8.
const FIELDS: [&str; 4] = ["Arid", "Temperate", "Tundra", "Arctic"];

/// One variant GameObject (fields naming the same one share it).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BiomeVariant {
    /// `activeSelf` in the asset: its parts are library parts, indexed by the lists below.
    pub active: bool,
    pub solids: Vec<u32>,
    pub ignores: Vec<u32>,
    pub prevent: Vec<u32>,
    pub triggers: Vec<u32>,
    /// An inactive variant's solid colliders.
    pub parts: Vec<Part>,
    pub materials: Vec<Option<PhysMaterial>>,
}

/// One enabled `BiomeVisuals` component.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BiomeSwitch {
    /// The component's GameObject below the root, as `Part::chain`.
    pub chain: Vec<Trs>,
    /// `OverrideBiome`: `ToOverride` whatever the position.
    pub fixed: Option<i32>,
    /// `EnvironmentVolumeOverrides` (environment mask, biome).
    pub env: Vec<(u32, i32)>,
    /// Variant per field.
    pub by_biome: [Option<u8>; 4],
    pub variants: Vec<BiomeVariant>,
}

#[derive(Clone, Default)]
pub(super) struct BiomeSet {
    pub switches: HashMap<u32, Vec<BiomeSwitch>>,
    /// The first variant mesh's index in `ColliderLibrary::meshes` once loaded (`adopt_biomes`).
    pub mesh_base: Option<usize>,
    /// A fresh bake's variant meshes (indexed from 0): the bake adds world meshes after its own, so
    /// it can't adopt them; it is saved, never placed.
    pub pending: Vec<Arc<TriMesh>>,
}

impl BiomeSet {
    /// Shifts every variant mesh index by `delta`.
    pub fn rebase(&mut self, delta: i64) {
        let parts = self.switches.values_mut().flatten().flat_map(|s| &mut s.variants).flat_map(|v| &mut v.parts);
        for part in parts {
            if let PartShape::Mesh { mesh, .. } = &mut part.shape {
                *mesh = (i64::from(*mesh) + delta) as u32;
            }
        }
    }
}

/// The walk's switches for one prefab and the variant GameObject each tag stands for.
#[derive(Default)]
pub(super) struct SwitchWalk {
    pub switches: Vec<BiomeSwitch>,
    slots: HashMap<i64, (u16, u8)>,
}

impl SwitchWalk {
    /// Notes a MonoBehaviour on a GameObject at `chain`: a `BiomeVisuals` by its fields (a
    /// disabled one never runs `OnEnable`).
    pub fn note(&mut self, v: &Value<'_>, chain: &[Trs]) {
        if FIELDS.iter().chain(&["OverrideBiome", "ToOverride"]).any(|f| v.get(f).is_none())
            || v.get("m_Enabled").and_then(Value::as_i64).unwrap_or(1) == 0
        {
            return;
        }
        let index = self.switches.len() as u16;
        let mut gos: Vec<i64> = Vec::new();
        let by_biome = FIELDS.map(|f| match v.get(f) {
            Some(Value::Pptr(0, id)) if *id != 0 => {
                let at = gos.iter().position(|g| g == id).unwrap_or_else(|| {
                    gos.push(*id);
                    gos.len() - 1
                });
                Some(at as u8)
            }
            _ => None,
        });
        for (k, go) in gos.iter().enumerate() {
            self.slots.insert(*go, (index, k as u8));
        }
        let int = |o: &Value<'_>, k: &str| o.get(k).and_then(Value::as_i64).unwrap_or(0);
        let fixed = (int(v, "OverrideBiome") == 1).then(|| int(v, "ToOverride") as i32);
        let overrides = v.get("EnvironmentVolumeOverrides").and_then(Value::as_array).unwrap_or(&[]);
        let env = overrides.iter().map(|o| (int(o, "Environment") as u32, int(o, "Biome") as i32)).collect();
        let variants = vec![BiomeVariant::default(); gos.len()];
        self.switches.push(BiomeSwitch { chain: chain.to_vec(), fixed, env, by_biome, variants });
    }

    /// The variant `go` is, noting its `activeSelf`; `None` for any other GameObject.
    pub fn enter(&mut self, go: i64, active: bool) -> Option<(u16, u8)> {
        let tag = *self.slots.get(&go)?;
        self.switches[usize::from(tag.0)].variants[usize::from(tag.1)].active = active;
        Some(tag)
    }
}

/// What a placement's switches change: the active variants they destroy, the ones they wake.
#[derive(Default, Debug, PartialEq)]
pub struct BiomePick {
    pub gone: Destroyed,
    /// (switch, variant) whose `parts` the placement gains, in creation order.
    pub added: Vec<(u16, u8)>,
}

impl BiomeSwitch {
    /// port: BiomeVisuals.OnEnable — `biome` is `TerrainMeta.BiomeMap.GetBiomeMaxType` at the
    /// component. TODO(exact): `EnvironmentVolumeOverrides` (EnvironmentManager.Get over the
    /// volumes spawned so far); the library holds no volume types, so they read the biome map.
    fn choice(&self, at: Vec3, biome: &impl Fn(Vec3) -> i32) -> Option<u8> {
        let num = self.fixed.unwrap_or_else(|| biome(at));
        match num {
            1 => self.by_biome[0],
            2 => self.by_biome[1],
            4 => self.by_biome[2],
            8 => self.by_biome[3],
            // Awake's _defaultSelection: the first field whose GameObject is active
            _ => self.by_biome.iter().flatten().copied().find(|&v| self.variants[usize::from(v)].active),
        }
    }
}

impl ColliderLibrary {
    pub fn biome_switches(&self, id: u32) -> &[BiomeSwitch] {
        self.biomes.switches.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Takes a baked or decoded switch set whose variant meshes are `meshes`.
    pub(super) fn adopt_biomes(&mut self, mut set: BiomeSet, meshes: Vec<Arc<TriMesh>>) {
        let base = self.own_mesh_count();
        self.meshes.truncate(base);
        set.rebase(base as i64);
        set.mesh_base = Some(base);
        set.pending = Vec::new();
        self.meshes.extend(meshes);
        self.biomes = set;
    }

    /// `meshes()` less the sidecars' (what `colliders5.bin` holds).
    pub fn own_mesh_count(&self) -> usize {
        self.biomes.mesh_base.or(self.toggled_base).unwrap_or(self.meshes.len())
    }

    /// port: BiomeVisuals.SetChoice — every variant but the choice is destroyed (pooled ones
    /// deactivated), the choice activated.
    pub fn biome_pick(&self, id: u32, position: Vec3, rotation: Quat, scale: Vec3, biome: impl Fn(Vec3) -> i32) -> BiomePick {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        let mut out = BiomePick::default();
        for (s, switch) in self.biome_switches(id).iter().enumerate() {
            let choice = switch.choice(place::chain_position(&switch.chain, &root), &biome);
            for (v, variant) in switch.variants.iter().enumerate() {
                match (Some(v as u8) == choice, variant.active) {
                    (false, true) => out.gone.merge(Destroyed {
                        solids: variant.solids.clone(),
                        ignores: variant.ignores.clone(),
                        prevent: variant.prevent.clone(),
                        triggers: variant.triggers.clone(),
                        // TODO(exact): a WaterVisibilityTrigger under a switch (the 26139947 bake has none)
                        water: Vec::new(),
                    }),
                    (true, false) => out.added.push((s as u16, v as u8)),
                    _ => {}
                }
            }
        }
        out
    }

    /// The woken variants' solids (`biome_pick`'s `added`) with their materials.
    pub fn variant_parts(&self, id: u32, added: &[(u16, u8)]) -> Vec<(&Part, Option<PhysMaterial>)> {
        if self.biomes.mesh_base.is_none() {
            return Vec::new();
        }
        let switches = self.biome_switches(id);
        added
            .iter()
            .flat_map(|&(s, v)| {
                let variant = &switches[usize::from(s)].variants[usize::from(v)];
                variant.parts.iter().zip(variant.materials.iter().copied())
            })
            .collect()
    }

    /// `variant_parts` at a placement, as `placed_parts`.
    pub fn placed_variants(&self, id: u32, added: &[(u16, u8)], position: Vec3, rotation: Quat, scale: Vec3) -> Vec<PlacedPart<'_>> {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        self.variant_parts(id, added).into_iter().filter_map(|(p, m)| self.placed_in(&self.meshes, p, p, &root, m)).collect()
    }

    /// `variant_parts` as map statics, as `instantiate_static` places parts.
    #[allow(clippy::too_many_arguments)]
    pub fn instantiate_variants(&self, id: u32, added: &[(u16, u8)], position: Vec3, rotation: Quat, scale: Vec3, out: &mut Vec<Collider>, excludes: &mut Vec<i32>) {
        let root = Trs { position, rotation: normalize_on_store(rotation), scale };
        for (part, _) in self.variant_parts(id, added) {
            if let Some(geom) = place::place(&self.meshes, part, &root, None, place::Form::Static) {
                out.push(Collider { geom, layer: part.layer, owner: 0, px: None });
                excludes.push(part.exclude_layers);
            }
        }
    }
}

#[cfg(test)]
#[path = "biome_visuals_tests.rs"]
mod tests;
