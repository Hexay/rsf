use super::{DistanceMode, Lod, RendererQuality, nested_guid, read, read_group};
use crate::object::{AssetRef, Value};
use std::collections::BTreeMap;

fn map(fields: &[(&str, Value<'static>)]) -> Value<'static> {
    Value::Map(
        fields
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect::<BTreeMap<_, _>>(),
    )
}

fn r(path_id: i64) -> AssetRef {
    AssetRef {
        file_id: 0,
        path_id,
    }
}

#[test]
fn renderer_lod_states_sort_and_keep_null_renderers() {
    let state = |d: f64, id: i64| {
        map(&[
            ("distance", Value::Float(d)),
            ("renderer", Value::Pptr(0, id)),
        ])
    };
    let v = map(&[
        ("DistanceMode", Value::Int(1)),
        ("minDistanceMultiplier", Value::Float(0.5)),
        (
            "States",
            Value::Array(vec![state(15.0, 9), state(0.0, 7), state(100.0, 0)]),
        ),
    ]);
    let Some(Lod::Renderers {
        mode,
        states,
        quality,
    }) = read("RendererLOD", &v)
    else {
        panic!("not a renderer LOD");
    };
    assert_eq!(mode, DistanceMode::Xz);
    assert_eq!(
        states,
        vec![(0.0, Some(r(7))), (15.0, Some(r(9))), (100.0, None)]
    );
    assert_eq!(
        quality,
        RendererQuality::Mesh {
            min_multiplier: 0.5
        }
    );
    assert!(matches!(
        read("TreeLOD", &v),
        Some(Lod::Renderers {
            quality: RendererQuality::Tree,
            ..
        })
    ));
    assert!(read("RendererBatch", &v).is_none());
}

#[test]
fn mesh_lod_reads_shadow_flags() {
    let v = map(&[(
        "States",
        Value::Array(vec![map(&[
            ("distance", Value::Float(1.0)),
            ("mesh", Value::Pptr(7, 42)),
            ("disableShadows", Value::Int(1)),
        ])]),
    )]);
    let Some(Lod::Meshes { states, .. }) = read("MeshLOD", &v) else {
        panic!("not a mesh LOD");
    };
    let mesh = AssetRef {
        file_id: 7,
        path_id: 42,
    };
    assert_eq!(states, vec![(1.0, Some(mesh), true)]);
}

#[test]
fn master_and_group() {
    let v = map(&[
        ("Distance", Value::Float(110.0)),
        ("ReplacementMesh", Value::Pptr(0, 5)),
        (
            "ChildComponents",
            Value::Array(vec![Value::Pptr(0, 1), Value::Pptr(0, 0)]),
        ),
    ]);
    let Some(Lod::Master {
        distance,
        replacement,
        children,
        ..
    }) = read("LODMasterMesh", &v)
    else {
        panic!("not a master");
    };
    assert_eq!((distance, replacement, children), (110.0, r(5), vec![r(1)]));

    let level = |h: f64, id: i64| {
        map(&[
            ("screenRelativeHeight", Value::Float(h)),
            (
                "renderers",
                Value::Array(vec![map(&[("renderer", Value::Pptr(0, id))])]),
            ),
        ])
    };
    let g = map(&[
        ("m_Size", Value::Float(3.0)),
        ("m_LODs", Value::Array(vec![level(0.25, 1), level(0.01, 2)])),
    ]);
    let Some(Lod::Group { size, levels, .. }) = read_group(&g) else {
        panic!("not a group");
    };
    assert_eq!(size, 3.0);
    assert_eq!(levels, vec![(0.25, vec![r(1)]), (0.01, vec![r(2)])]);
}

#[test]
fn nested_prefab_guid_by_script() {
    let v = map(&[("prefab", map(&[("guid", Value::Str("8198795c".into()))]))]);
    assert_eq!(nested_guid("TreeEntity", &v).as_deref(), Some("8198795c"));
    assert_eq!(nested_guid("Door", &v), None);
}
