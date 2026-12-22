use super::*;
use crate::layers::layer;
use crate::math::unity::euler;
use crate::math::v3;

#[test]
fn an_entity_part_has_the_static_forms_pruner_shape() {
    let mesh = TriMesh::new(vec![v3(0.0, 0.0, 0.0), v3(0.3, 0.1, 1.0), v3(1.0, 0.7, 0.0)], &[0, 1, 2]).unwrap_or_else(|| panic!("mesh"));
    let meshes = [Arc::new(mesh)];
    let c = v3(0.1, -0.4, 0.7);
    let shapes = [
        PartShape::Box { center: c, size: v3(1.0, 2.0, 3.0) },
        PartShape::Sphere { center: c, radius: 0.6 },
        PartShape::Capsule { center: c, radius: 0.3, height: 1.7, direction: 2 },
        PartShape::Mesh { mesh: 0, convex: false },
        PartShape::Mesh { mesh: 0, convex: true },
    ];
    let level = |k: f32| Trs { position: v3(k, 2.0 - k, 0.3 * k), rotation: euler(31.0 * k, 77.0, 13.0 * k), scale: v3(1.0, 1.0 + 0.2 * k, 0.9) };
    for shape in shapes {
        for depth in 0..4u8 {
            let part = Part { layer: layer::WORLD, exclude_layers: 0, chain: (0..depth).map(|k| level(f32::from(k))).collect(), shape };
            for turn in 0..36u8 {
                let root = Trs { position: v3(-812.3, 14.7, 455.1), rotation: euler(0.0, f32::from(turn) * 10.3, 0.0), scale: Vec3::ONE };
                let (geom, px) = entity(&meshes, &part, &root, None).unwrap_or_else(|| panic!("placed"));
                assert_eq!(format!("{geom:?}"), format!("{:?}", place(&meshes, &part, &root, None, Form::Entity).unwrap_or_else(|| panic!("placed"))));
                assert_eq!(format!("{px:?}"), format!("{:?}", px_shape(&meshes, &part, &root, None)));
            }
        }
    }
}
