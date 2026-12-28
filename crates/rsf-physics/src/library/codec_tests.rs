use super::*;
use crate::library::NO_MESH;
use crate::shape::Geom;

fn triangle(z: f32) -> Arc<TriMesh> {
    Arc::new(
        TriMesh::new(
            vec![v3(0.0, 0.0, 0.0), v3(0.0, 0.0, z), v3(1.0, 0.0, 0.0)],
            &[0, 1, 2],
        )
        .unwrap_or_else(|| panic!("mesh")),
    )
}

fn parts() -> Vec<Part> {
    let trs = Trs {
        position: v3(1.0, 2.0, 3.0),
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };
    vec![
        Part {
            layer: 16,
            exclude_layers: 0,
            chain: vec![],
            shape: PartShape::Mesh {
                mesh: 0,
                convex: false,
            },
        },
        Part {
            layer: 0,
            exclude_layers: 0,
            chain: vec![trs],
            shape: PartShape::Box {
                center: v3(0.5, 0.0, 0.0),
                size: Vec3::ONE,
            },
        },
        Part {
            layer: 30,
            exclude_layers: 0,
            chain: vec![trs, trs],
            shape: PartShape::Capsule {
                center: Vec3::ZERO,
                radius: 0.5,
                height: 3.0,
                direction: 1,
            },
        },
        Part {
            layer: 8,
            exclude_layers: 0x1000,
            chain: vec![],
            shape: PartShape::Sphere {
                center: Vec3::ZERO,
                radius: 2.0,
            },
        },
    ]
}

fn library() -> ColliderLibrary {
    let mut lib = ColliderLibrary::new(
        "25675327".into(),
        HashMap::from([(42, parts())]),
        vec![triangle(1.0), triangle(0.5)],
    );
    lib.stages = HashMap::from([(42, vec![vec![0], vec![1], vec![NO_MESH]])]);
    lib
}

#[test]
fn a_library_round_trips() {
    let lib = library();
    let back = decode(&encode(&lib)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.build, "25675327");
    assert_eq!(back.prefab(42), Some(parts().as_slice()));
    assert_eq!(back.meshes()[0].vertices(), lib.meshes()[0].vertices());
    assert_eq!(back.stages(42), lib.stages(42));
    assert!(decode(&encode(&lib)[..20]).is_err());
    assert!(back.excludes(42, 8, 0x1000) && !back.excludes(42, 16, 0x1000) && !back.excludes(42, 9, 0x1000));
}

#[test]
fn terrain_ignore_volumes_ride_in_a_trailing_section() {
    let mut lib = library();
    let plain = encode(&lib);
    lib.ignores = HashMap::from([(42, parts()[..1].to_vec())]);
    let bytes = encode(&lib);
    assert_eq!(&bytes[..plain.len()], plain.as_slice(), "a pre-volume reader sees the same library");
    let back = decode(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.ignores(42), &parts()[..1]);
    assert!(decode(&plain).is_ok_and(|l| l.ignore_count() == 0));
}

#[test]
fn prevent_building_triggers_follow_an_ignore_section() {
    let mut lib = library();
    let plain = encode(&lib);
    lib.prevent = HashMap::from([(42, vec![(parts()[0].clone(), "Harbor".to_owned()), (parts()[1].clone(), String::new())])]);
    let bytes = encode(&lib);
    assert_eq!(&bytes[..plain.len() + 8], [plain.as_slice(), b"IGNR", &[0; 4]].concat(), "an empty IGNR leads");
    let back = decode(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.prevent(42), lib.prevent(42));
    assert_eq!(back.ignore_count(), 0);
    let mut placed = Vec::new();
    let mut back = back;
    back.set_prevent_marks(42, [0, 0x200].map(|flags| crate::library::ColliderMarks { flags, ignore_wire_check: false }).to_vec());
    back.instantiate_prevent(42, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE, &mut placed);
    assert_eq!(placed.iter().map(|(_, t)| (t.monument.as_str(), t.flags)).collect::<Vec<_>>(), [("Harbor", 0), ("", 0x200)]);
}

#[test]
fn world_parts_and_materials_follow_the_prevent_section() {
    use crate::library::{PhysMaterial, WorldPart};
    let mut lib = library();
    let plain = encode(&lib);
    let mat = PhysMaterial { static_friction: 0.3, dynamic_friction: 0.25, bounciness: 0.1, friction_combine: 1, bounce_combine: 3 };
    lib.materials = vec![mat];
    lib.part_materials = HashMap::from([(42, vec![super::super::actors::NO_MATERIAL, 0, 0, 0])]);
    let root = Trs { position: v3(5.0, 6.0, 7.0), rotation: Quat::IDENTITY, scale: Vec3::ONE };
    lib.world = vec![WorldPart { map: 1 << 40 | 7, name: "Road_0/Road_Mesh".into(), root, part: parts()[0].clone(), material: 0 }];
    let bytes = encode(&lib);
    assert_eq!(&bytes[..plain.len() + 16], [plain.as_slice(), b"IGNR", &[0; 4], b"PRVB", &[0; 4]].concat());
    let back = decode(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.world_parts(), lib.world_parts());
    assert_eq!((back.part_material(42, 0), back.part_material(42, 1)), (None, Some(mat)));
    let placed = back.placed_world(1 << 40 | 7);
    assert_eq!((placed.len(), placed[0].position, placed[0].material), (1, v3(5.0, 6.0, 7.0), Some(mat)));
    assert!(back.placed_world(7).is_empty());
    let mut statics = Vec::new();
    back.instantiate_world(1 << 40 | 7, &mut statics, &mut Vec::new());
    back.instantiate_world(7, &mut statics, &mut Vec::new());
    assert_eq!(statics.len(), 1);
}

#[test]
fn stages_swap_and_disable_the_resource_mesh_collider() {
    let lib = library();
    let mesh_of = |stage| {
        let mut out = Vec::new();
        lib.instantiate_stage(42, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE, 7, stage, &mut out);
        let meshes: Vec<usize> = out
            .iter()
            .filter_map(|c| match &c.geom {
                Geom::Mesh { mesh, .. } => lib.meshes().iter().position(|m| Arc::ptr_eq(m, mesh)),
                _ => None,
            })
            .collect();
        (out.len(), meshes)
    };
    assert_eq!(mesh_of(0), (4, vec![0]));
    assert_eq!(mesh_of(1), (4, vec![1]));
    assert_eq!(mesh_of(2), (3, vec![]));
}

#[test]
fn destroyers_and_seeds_round_trip_and_remove_their_parts() {
    use crate::library::{DestroyKind, Destroyer, drop_indices};
    let mut lib = library();
    let d = |kind, solids: Vec<u32>| Destroyer { kind, chain: parts()[1].chain.clone(), solids, ignores: vec![], prevent: vec![0] };
    lib.destroyers = HashMap::from([(
        42,
        vec![
            d(DestroyKind::Random { seed: 3, probability: 1.0 }, vec![1, 2]),
            d(DestroyKind::Random { seed: 3, probability: 0.0 }, vec![0]),
            d(DestroyKind::NoBuildZone, vec![2, 3]),
        ],
    )]);
    lib.seeds = HashMap::from([(1 << 40 | 7, 12345)]);
    let back = decode(&encode(&lib)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((back.destroyers(42), back.world_seed(1 << 40 | 7)), (lib.destroyers(42), Some(12345)));
    let gone = back.destroyed(42, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE, 12345, |at| at == v3(1.0, 2.0, 3.0));
    assert_eq!((gone.solids, gone.prevent), (vec![1, 2, 3], vec![0]));
    assert_eq!(back.reroot_level(42, 2), 0, "a bake without RERT keeps every chain");
    let mut v = vec!['a', 'b', 'c', 'd', 'e', 'f'];
    drop_indices(&mut v, 2, &[0, 2, 3]);
    assert_eq!(v, ['a', 'b', 'd']);
}

#[test]
fn reroot_levels_round_trip_and_cut_static_chains_only() {
    let mut lib = library();
    lib.reroots = HashMap::from([(42, vec![0, 0, 1, 0])]);
    let bytes = encode(&lib);
    assert_eq!(&bytes[bytes.len() - 32..bytes.len() - 28], b"RERT");
    let back = decode(&bytes).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((back.reroot_level(42, 2), back.reroot_level(42, 1), back.reroot_level(7, 0)), (1, 0, 0));
    let q = crate::math::unity::normalize_on_store(quat(0.0, 0.6, 0.0, 0.8));
    let root = Trs { position: v3(5.0, 0.0, 0.0), rotation: q, scale: v3(1.1, 1.0, 1.1) };
    let (rest, at) = super::super::reroot::reroot(&parts()[2], &root, 1).unwrap_or_else(|| panic!("level 1"));
    assert_eq!((rest.chain.len(), at.position), (1, super::super::place::chain_position(&parts()[2].chain[..1], &root)));
    let mut out = Vec::new();
    back.instantiate(42, root.position, q, root.scale, 0, &mut out);
    let rerooted = super::super::place::place(back.meshes(), &rest, &at, None, super::super::place::Form::Static);
    assert_eq!(format!("{:?}", out[2].geom), format!("{rerooted:?}").trim_start_matches("Some(").trim_end_matches(')'));
}
