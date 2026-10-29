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
    back.instantiate_prevent(42, Vec3::ZERO, Quat::IDENTITY, Vec3::ONE, &mut placed);
    assert_eq!(placed.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>(), ["Harbor", ""]);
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
