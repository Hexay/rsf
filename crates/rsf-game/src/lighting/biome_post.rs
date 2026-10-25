//! The biome volumes' weights follow the biome under the camera, as the client's post volume
//! stack does. Fitted to the 2026-10-25 RenderDoc capture (client 26140533) to 5 digits on every
//! grading constant: weight = 1 - (1 - w)^2 of the point-sampled biome plane w, the biome
//! volumes blended after the others in biome order (Arid, Temperate, Tundra, Arctic, Jungle).
//! spawn_square/hill_slope (tundra 1) get the tundra profile, the beach (tundra 0.66 / arctic
//! 0.34) a blend. The client code itself is not traced (docs/client/SKY.md step 7).

use super::exposure::AutoExposure;
use super::grade::PostSettings;
use super::post::RustPost;
use crate::convert;
use crate::sky::SkyAssets;
use crate::terrain::WorldMap;
use bevy::prelude::*;
use rsf_assets::sky::post::Volume;

/// Volume profile per biome plane, in blend order.
const PROFILES: [&str; 5] = [
    "main_biome_arid_RRP",
    "main_biome_temperate_RRP",
    "main_biome_tundra_RRP",
    "main_biome_arctic_RRP",
    "main_biome_jungle_RRP",
];

/// Temperate: the client's choice without a biome map.
const NO_MAP: [f32; 5] = [0.0, 1.0, 0.0, 0.0, 0.0];

/// Re-blend only for a change larger than this in any weight.
const EPSILON: f32 = 1e-3;

/// Biome planes (Arid, Temperate, Tundra, Arctic, Jungle) at the texel under Unity (x, z);
/// Jungle is what the four stored planes leave.
pub fn biome_weights(map: &rustmap_format::Map, x: f32, z: f32) -> [f32; 5] {
    let Some(layer) = map.layer("biome") else {
        return NO_MAP;
    };
    let Some((planes, res)) = rustmap_format::layers::biome_planes(layer.len()) else {
        return NO_MAP;
    };
    let size = map.world.size as f32;
    let index = |c: f32| (((c + size * 0.5) / size * res as f32) as isize).clamp(0, res as isize - 1) as usize;
    let (ix, iz) = (index(x), index(z));
    let mut w = [0.0; 5];
    for (p, out) in w.iter_mut().enumerate().take(planes.min(4)) {
        *out = f32::from(layer[(p * res + iz) * res + ix]) / 255.0;
    }
    w[4] = (1.0 - w[..4].iter().sum::<f32>()).max(0.0);
    w
}

/// The volumes with the biome profiles moved last, in biome order, each weighted by its biome.
pub fn weighted(volumes: &[Volume], w: [f32; 5]) -> Vec<Volume> {
    let mut out: Vec<Volume> = volumes
        .iter()
        .filter(|v| !PROFILES.contains(&v.profile.as_str()))
        .cloned()
        .collect();
    for (profile, b) in PROFILES.iter().zip(w) {
        if let Some(v) = volumes.iter().find(|v| v.profile == *profile) {
            let mut v = v.clone();
            v.weight = 1.0 - (1.0 - b) * (1.0 - b);
            out.push(v);
        }
    }
    out
}

/// Re-blends the post settings for the biome at the camera.
pub fn follow_biome(
    world: Option<Res<WorldMap>>,
    sky: Option<Res<SkyAssets>>,
    ae: Option<ResMut<AutoExposure>>,
    mut cams: Query<(&GlobalTransform, &mut RustPost), With<Camera3d>>,
    mut last: Local<Option<[f32; 5]>>,
) {
    let (Some(world), Some(sky), Some(mut ae)) = (world, sky, ae) else {
        return;
    };
    let Some((t, mut post)) = cams.iter_mut().next() else {
        return;
    };
    let [x, _, z] = convert::position(t.translation().to_array());
    let w = biome_weights(&world.map, x, z);
    if last.is_some_and(|l| l.iter().zip(&w).all(|(a, b)| (a - b).abs() < EPSILON)) {
        return;
    }
    *last = Some(w);
    let settings = PostSettings::from_volumes(&weighted(&sky.0.volumes, w));
    *post = RustPost::new(&settings, ae.exposure);
    debug!("post: biome {w:?}");
    ae.settings = settings;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_weight_curve() {
        let v = |p: &str| Volume {
            profile: p.into(),
            priority: 0.0,
            weight: 1.0,
            components: Vec::new(),
        };
        let vols = [v("main_biome_temperate_RRP"), v("main_base_RRP"), v("main_biome_arctic_RRP"), v("main_biome_tundra_RRP")];
        let out = weighted(&vols, [0.0, 0.0, 0.6627451, 0.3372549, 0.0]);
        let names: Vec<&str> = out.iter().map(|v| v.profile.as_str()).collect();
        assert_eq!(names, ["main_base_RRP", "main_biome_temperate_RRP", "main_biome_tundra_RRP", "main_biome_arctic_RRP"]);
        assert!((out[2].weight - 0.88626).abs() < 1e-4 && (out[3].weight - 0.56077).abs() < 1e-4);
        assert_eq!(out[1].weight, 0.0);
    }
}
