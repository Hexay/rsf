//! Per-instance choice of a prefab's `BiomeVisuals` variant (`prefab::biome`): every variant
//! spawns hidden, and once the instance has a world position the variant for the biome there is
//! shown (`TerrainBiomeMap.GetBiomeMaxType`: the strongest biome texel, point-sampled; Temperate
//! without a map, as the client does without a biome map).

use crate::convert;
use crate::terrain::WorldMap;
use bevy::prelude::*;

/// Temperate: the client's choice when no biome map exists.
const NO_MAP: u32 = 2;

/// On an anchor at the component's GameObject until resolved.
#[derive(Component)]
pub struct BiomeChoice {
    pub switch: crate::prefab::biome::BiomeSwitch,
    /// Entity per variant node.
    pub variants: Vec<(usize, Entity)>,
}

pub struct BiomeSwitchPlugin;

impl Plugin for BiomeSwitchPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            choose_biome_variants.after(TransformSystems::Propagate),
        );
    }
}

/// `TerrainBiome` bit of the strongest biome plane at Unity (x, z); ties go to the later plane.
pub fn biome_max_type(map: &rustmap_format::Map, x: f32, z: f32) -> u32 {
    map.layer("biome")
        .map_or(NO_MAP, |l| layer_max_type(l, map.world.size as f32, x, z))
}

fn layer_max_type(layer: &[u8], size: f32, x: f32, z: f32) -> u32 {
    let Some((planes, res)) = rustmap_format::layers::biome_planes(layer.len()) else {
        return NO_MAP;
    };
    let index = |c: f32| (((c + size * 0.5) / size * res as f32) as isize).clamp(0, res as isize - 1) as usize;
    let (ix, iz) = (index(x), index(z));
    let mut best = (0u8, 0usize);
    for p in 0..planes {
        let v = layer[(p * res + iz) * res + ix];
        if v >= best.0 {
            best = (v, p);
        }
    }
    1 << best.1
}

fn choose_biome_variants(
    mut commands: Commands,
    pending: Query<(Entity, &BiomeChoice, &GlobalTransform)>,
    map: Option<Res<WorldMap>>,
    mut vis: Query<&mut Visibility>,
) {
    for (e, c, at) in &pending {
        // The z mirror is its own inverse.
        let p = convert::position(at.translation().to_array());
        let biome = map.as_ref().map_or(NO_MAP, |m| biome_max_type(&m.map, p[0], p[2]));
        let chosen = c.switch.choice(biome);
        let entity = c.variants.iter().find(|(n, _)| Some(*n) == chosen);
        if let Some((_, ent)) = entity
            && let Ok(mut v) = vis.get_mut(*ent)
        {
            *v = Visibility::Inherited;
        }
        commands.entity(e).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::layer_max_type;

    #[test]
    fn strongest_plane_point_sampled_ties_to_later() {
        // 4 planes of 2x2 (Arid, Temperate, Tundra, Arctic), map size 100.
        let mut l = vec![0u8; 16];
        l[0] = 200; // Arid at texel (0, 0)
        l[4 + 3] = 90; // Temperate at (1, 1)
        l[8 + 3] = 90; // Tundra ties at (1, 1)
        assert_eq!(layer_max_type(&l, 100.0, -25.0, -25.0), 1);
        assert_eq!(layer_max_type(&l, 100.0, 25.0, 25.0), 4);
        assert_eq!(layer_max_type(&l, 100.0, 999.0, 999.0), 4, "clamped");
        assert_eq!(layer_max_type(&[0; 7], 100.0, 0.0, 0.0), 2, "not a biome layer");
    }
}
