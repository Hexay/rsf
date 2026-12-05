use std::collections::HashMap;
use std::sync::Arc;

use super::super::{codec, codec_biome};
use super::*;
use crate::layers::layer;
use crate::math::v3;

fn tri() -> Arc<TriMesh> {
    Arc::new(TriMesh::new(vec![v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)], &[0, 1, 2]).unwrap_or_else(|| panic!("mesh")))
}

/// Prefab 7: a temperate box (active, part 0), a prevent-movement box (part 1), and an arctic
/// mesh variant; arid and tundra unset.
fn library() -> ColliderLibrary {
    let solid = || Part { layer: layer::WORLD, exclude_layers: 0, chain: vec![], shape: PartShape::Box { center: Vec3::ZERO, size: Vec3::ONE } };
    let mut lib = ColliderLibrary::new("b".into(), HashMap::from([(7, vec![solid(), solid()])]), vec![tri()]);
    let temperate = BiomeVariant { active: true, solids: vec![0], ..Default::default() };
    let arctic_part = Part { layer: layer::WORLD, exclude_layers: 0, chain: vec![], shape: PartShape::Mesh { mesh: 0, convex: false } };
    let arctic = BiomeVariant { parts: vec![arctic_part], materials: vec![None], ..Default::default() };
    let switch = BiomeSwitch { by_biome: [None, Some(0), None, Some(1)], variants: vec![temperate, arctic], ..Default::default() };
    lib.adopt_biomes(BiomeSet { switches: HashMap::from([(7, vec![switch])]), ..BiomeSet::default() }, vec![tri()]);
    lib
}

#[test]
fn variant_meshes_follow_the_library_and_stay_out_of_colliders_bin() {
    let lib = library();
    assert_eq!((lib.meshes().len(), lib.own_mesh_count()), (2, 1));
    let PartShape::Mesh { mesh, .. } = lib.biome_switches(7)[0].variants[1].parts[0].shape else { panic!("mesh part") };
    assert_eq!(mesh, 1);
    let plain = ColliderLibrary::new("b".into(), lib.prefabs.clone(), vec![tri()]);
    assert_eq!(codec::encode(&lib), codec::encode(&plain));
    let bytes = codec_biome::encode(&lib.build, &lib.biomes, &lib.meshes()[1..]);
    let (build, set, meshes) = codec_biome::decode(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((build.as_str(), meshes.len()), ("b", 1));
    let mut back = plain;
    back.adopt_biomes(set, meshes);
    assert_eq!(back.biome_switches(7), lib.biome_switches(7));
}

#[test]
fn the_pick_swaps_variants_and_an_unset_field_destroys_them_all() {
    let lib = library();
    let at = |b: i32| lib.biome_pick(7, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE, move |_| b);
    assert_eq!(at(2), BiomePick::default());
    let arctic = at(8);
    assert_eq!((arctic.gone.solids.as_slice(), arctic.added.as_slice()), (&[0][..], &[(0, 1)][..]));
    let arid = at(1);
    assert_eq!((arid.gone.solids.as_slice(), arid.added.len()), (&[0][..], 0));
    assert_eq!(at(16), BiomePick::default(), "anything else keeps the asset's active variant");
    assert_eq!(lib.placed_variants(7, &arctic.added, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE).len(), 1);
}
