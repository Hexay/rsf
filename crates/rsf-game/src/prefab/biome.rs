//! `BiomeVisuals`: a prefab carries one child per biome (Arid, Temperate, Tundra, Arctic) and an
//! instance shows the one for the biome at its position, else the prefab's first active one
//! (port of `BiomeVisuals.OnEnable`; `EnvironmentVolumeOverrides` are not read). The walk keeps
//! the inactive variants (`Walker::variant_gos`); `crate::biome_switch` picks per instance.

use super::walk::{Key, Walker};
use rsf_assets::Located;
use rsf_assets::object::Value;

/// Field per `TerrainBiome` bit 1, 2, 4, 8.
const FIELDS: [&str; 4] = ["Arid", "Temperate", "Tundra", "Arctic"];

/// One `BiomeVisuals` component, resolved to nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct BiomeSwitch {
    /// The component's GameObject: the biome is read at its position.
    pub node: usize,
    /// Node per biome (Arid, Temperate, Tundra, Arctic); None when unset.
    pub variants: [Option<usize>; 4],
    /// The first variant active in the prefab: the choice for any other biome.
    pub default: Option<usize>,
    /// `OverrideBiome`: this `TerrainBiome` bit whatever the position.
    pub fixed: Option<u32>,
}

impl BiomeSwitch {
    /// The node to show for a `TerrainBiome` bit (`BiomeVisuals.SetChoice`).
    pub fn choice(&self, biome: u32) -> Option<usize> {
        let biome = self.fixed.unwrap_or(biome);
        match biome {
            1 | 2 | 4 | 8 => self.variants[biome.trailing_zeros() as usize],
            _ => self.default,
        }
    }

    /// Every distinct variant node.
    pub fn nodes(&self) -> impl Iterator<Item = usize> + '_ {
        let v = &self.variants;
        v.iter()
            .enumerate()
            .filter_map(move |(i, n)| n.filter(|n| !v[..i].contains(&Some(*n))))
    }
}

pub(super) struct FoundBiome {
    node: usize,
    keys: [Option<Key>; 4],
    fixed: Option<u32>,
}

impl Walker<'_> {
    pub(super) fn record_biome_visuals(&mut self, loc: Located<'static>, node: usize, v: &Value<'_>) {
        let res = self.st.db.res;
        let keys = FIELDS.map(|f| {
            let r = v.get(f)?.as_asset_ref()?;
            let at = res.resolve(loc.section, r).ok()??;
            Some((at.section, at.object.path_id))
        });
        self.variant_gos.extend(keys.iter().flatten());
        let fixed = (v.get("OverrideBiome").and_then(Value::as_i64) == Some(1))
            .then(|| v.get("ToOverride").and_then(Value::as_i64).unwrap_or(0) as u32);
        self.found_biomes.push(FoundBiome { node, keys, fixed });
    }
}

pub(super) fn resolve(w: &mut Walker<'_>) {
    for f in std::mem::take(&mut w.found_biomes) {
        let variants = f.keys.map(|k| k.and_then(|k| w.gameobjects.get(&k).copied()));
        let default = f
            .keys
            .iter()
            .zip(variants)
            .find(|(k, n)| n.is_some() && k.is_some_and(|k| w.active_gos.contains(&k)))
            .and_then(|(_, n)| n);
        w.def.biomes.push(BiomeSwitch {
            node: f.node,
            variants,
            default,
            fixed: f.fixed,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::BiomeSwitch;

    #[test]
    fn choice_follows_biome_then_default() {
        let s = BiomeSwitch {
            node: 0,
            variants: [Some(1), Some(2), Some(1), Some(3)],
            default: Some(2),
            fixed: None,
        };
        assert_eq!(s.choice(1), Some(1));
        assert_eq!(s.choice(8), Some(3));
        assert_eq!(s.choice(16), Some(2), "jungle: default");
        assert_eq!(s.nodes().collect::<Vec<_>>(), vec![1, 2, 3]);
        let f = BiomeSwitch { fixed: Some(8), ..s };
        assert_eq!(f.choice(1), Some(3));
    }
}
