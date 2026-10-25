use super::*;

fn reg(rows: Vec<[Option<f32>; 4]>) -> Vec<(String, Vec<[Option<f32>; 4]>)> {
    vec![("unity_ObjectToWorld".into(), rows)]
}

#[test]
fn world_from_row_major_translation() {
    let r = reg(vec![
        [Some(1.0), Some(0.0), Some(0.0), Some(5.0)],
        [Some(0.0), Some(1.0), Some(0.0), Some(6.0)],
        [Some(0.0), Some(0.0), Some(1.0), Some(7.0)],
        [Some(0.0); 4],
    ]);
    assert_eq!(world_of(&r), Some([5.0, 6.0, 7.0]));
    // A null (NaN) component means no usable position.
    let r2 = reg(vec![
        [Some(1.0), Some(0.0), Some(0.0), None],
        [Some(0.0); 4],
        [Some(0.0); 4],
    ]);
    assert_eq!(world_of(&r2), None);
    assert_eq!(world_of(&[]), None);
}

#[test]
fn surface_excludes_pipeline_and_effects() {
    assert!(is_surface("Rust/Standard"));
    assert!(is_surface("Core/Foliage"));
    assert!(!is_surface("Hidden/RustRenderPipeline/DeferredLighting"));
    assert!(!is_surface("Rust/Standard Decal"));
    assert!(!is_surface("Rust/CloudDisplay"));
    // Ocean/terrain are surfaces; the report annotates them (ours draws via its own path).
    assert!(is_surface("Nature/Water/Ocean"));
}

fn van(shader: &str, indices: u32, world: Option<[f32; 3]>) -> VanDraw {
    VanDraw {
        eid: 0,
        shader: shader.into(),
        path: String::new(),
        instances: 1,
        num_indices: indices,
        uses: 1,
        world,
        consts: Vec::new(),
    }
}

fn ours_at(shader: &str, pos: [f32; 3]) -> OursDraw {
    OursDraw {
        world: [0.0, 0.0, 0.0, pos[0], 0.0, 0.0, 0.0, pos[1], 0.0, 0.0, 0.0, pos[2]],
        kind: "prefab".into(),
        shader: shader.into(),
        material: "m".into(),
        mat_path_id: 0,
        mesh_cab: String::new(),
        mesh_path_id: 0,
        submesh: 0,
        index_count: 100,
        colors: Vec::new(),
        textures: Vec::new(),
    }
}

#[test]
fn pairs_by_nearest_position_with_missing_and_extra() {
    let van = vec![
        van("Rust/Standard", 300, Some([0.0, 0.0, 0.0])), // near ours[0]
        van("Rust/Standard", 300, Some([100.0, 0.0, 0.0])), // no ours nearby -> missing
    ];
    let ours = vec![
        ours_at("Rust/Standard", [0.1, 0.0, 0.0]), // matches van[0]
        ours_at("Rust/Standard", [50.0, 0.0, 0.0]), // unmatched -> extra
    ];
    let pairs = pair_objects(&van, &ours);
    let matched = pairs.iter().filter(|p| p.van.is_some() && p.ours.is_some()).count();
    let missing = pairs.iter().filter(|p| p.van.is_some() && p.ours.is_none()).count();
    let extra = pairs.iter().filter(|p| p.van.is_none() && p.ours.is_some()).count();
    assert_eq!((matched, missing, extra), (1, 1, 1));
}
