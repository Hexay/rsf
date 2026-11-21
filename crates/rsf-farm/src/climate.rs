//! `Climate`'s biome blend for a position: which two climates `GetTemperature` / `GetRain` lerp
//! between, and by how much. The climates' curves are data; [`Env::leaf`](crate::model::Env)
//! still answers the temperature itself.

/// `Climate.Arid` … `Climate.DeepSea`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Params {
    Arid,
    Temperate,
    Tundra,
    Arctic,
    Jungle,
    DeepSea,
}

/// `climateLookup`, by `TerrainBiome` index.
const LOOKUP: [Params; 5] = [Params::Arid, Params::Temperate, Params::Tundra, Params::Arctic, Params::Jungle];

/// What the blend asks the engine.
pub trait ClimateEnv {
    /// `DeepSeaManager.IsInsideDeepSea(pos)`.
    fn inside_deep_sea(&mut self, pos: [f32; 3]) -> bool;
    /// `TerrainMeta.BiomeMap != null`
    fn has_biome_map(&mut self) -> bool;
    /// `TerrainMeta.BiomeMap.GetBiomeMaxType(pos, mask)`.
    fn biome_max_type(&mut self, pos: [f32; 3], mask: i32) -> i32;
    /// `TerrainMeta.BiomeMap.GetBiome(pos, mask)`.
    fn biome(&mut self, pos: [f32; 3], mask: i32) -> f32;
}

/// port: TerrainBiome.TypeToIndex — `type2index[id]`; `None` where the dictionary throws.
pub fn type_to_index(id: i32) -> Option<usize> {
    match id {
        1 => Some(0),
        2 => Some(1),
        4 => Some(2),
        8 => Some(3),
        16 => Some(4),
        32 => Some(5),
        _ => None,
    }
}

/// port: Climate.FindBlendParameters(Vector3,ClimateParameters&,ClimateParameters&) — `(src, dst,
/// t)`. `None` where vanilla throws: a biome type outside `type2index`, or DeepSea's index 5 past
/// the five-entry `climateLookup`.
pub fn find_blend_parameters(env: &mut dyn ClimateEnv, pos: [f32; 3]) -> Option<(Params, Params, f32)> {
    if env.inside_deep_sea(pos) {
        return Some((Params::DeepSea, Params::DeepSea, 1.0));
    }
    if !env.has_biome_map() {
        return Some((Params::Temperate, Params::Temperate, 0.5));
    }
    let first = env.biome_max_type(pos, -1);
    let second = env.biome_max_type(pos, !first);
    let src = *LOOKUP.get(type_to_index(first)?)?;
    let dst = *LOOKUP.get(type_to_index(second)?)?;
    Some((src, dst, env.biome(pos, second)))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct T {
        deep: bool,
        map: bool,
        types: [i32; 2],
        masks: Vec<i32>,
    }

    impl ClimateEnv for T {
        fn inside_deep_sea(&mut self, _: [f32; 3]) -> bool {
            self.deep
        }
        fn has_biome_map(&mut self) -> bool {
            self.map
        }
        fn biome_max_type(&mut self, _: [f32; 3], mask: i32) -> i32 {
            self.masks.push(mask);
            self.types[self.masks.len() - 1]
        }
        fn biome(&mut self, _: [f32; 3], mask: i32) -> f32 {
            mask as f32 / 100.0
        }
    }

    fn env(deep: bool, map: bool, types: [i32; 2]) -> T {
        T { deep, map, types, masks: Vec::new() }
    }

    #[test]
    fn deep_sea_then_no_map() {
        assert_eq!(find_blend_parameters(&mut env(true, true, [1, 2]), [0.0; 3]), Some((Params::DeepSea, Params::DeepSea, 1.0)));
        assert_eq!(find_blend_parameters(&mut env(false, false, [1, 2]), [0.0; 3]), Some((Params::Temperate, Params::Temperate, 0.5)));
    }

    #[test]
    fn second_biome_excludes_the_first_and_weights_the_blend() {
        let mut e = env(false, true, [4, 16]);
        assert_eq!(find_blend_parameters(&mut e, [0.0; 3]), Some((Params::Tundra, Params::Jungle, 0.16)));
        assert_eq!(e.masks, [-1, !4]);
        assert_eq!(find_blend_parameters(&mut env(false, true, [32, 1]), [0.0; 3]), None);
        assert_eq!(find_blend_parameters(&mut env(false, true, [2, 0]), [0.0; 3]), None);
    }
}
