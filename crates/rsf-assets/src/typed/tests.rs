use super::*;
use crate::object::{self, Value};
use crate::serialized::{CLASS_GAMEOBJECT, Object, SerializedFile};
use crate::typetree::{Node, TypeInfo};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn half_floats() {
    assert_eq!(half_to_f32(0x3c00), 1.0);
    assert_eq!(half_to_f32(0xc000), -2.0);
    assert_eq!(half_to_f32(0x7bff), 65504.0);
    assert_eq!(half_to_f32(0x0001), 2f32.powi(-24));
    assert_eq!(half_to_f32(0x03ff), 1023.0 * 2f32.powi(-24));
    assert_eq!(half_to_f32(0x0400), 2f32.powi(-14));
    assert_eq!(half_to_f32(0x8000).to_bits(), 0x8000_0000);
    assert_eq!(half_to_f32(0x7c00), f32::INFINITY);
    assert!(half_to_f32(0x7e00).is_nan());
}

#[test]
fn every_vertex_format() {
    use VertexFormat::*;
    let cases: [(VertexFormat, &[u8], f32, u32); 16] = [
        (Float32, &1.5f32.to_le_bytes(), 1.5, 1),
        (Float16, &[0x00, 0x3c], 1.0, 1),
        (UNorm8, &[255], 1.0, 1),
        (UNorm8, &[51], 0.2, 0),
        (SNorm8, &[127], 1.0, 1),
        (SNorm8, &[0x81], -1.0, 0),
        (SNorm8, &[0x80], -1.0, 0),
        (UNorm16, &[0xff, 0xff], 1.0, 1),
        (SNorm16, &[0x00, 0x80], -1.0, 0),
        (SNorm16, &[0xff, 0x7f], 1.0, 1),
        (UInt8, &[200], 200.0, 200),
        (SInt8, &[0xfe], -2.0, (-2i32) as u32),
        (UInt16, &[0x34, 0x12], 4660.0, 0x1234),
        (SInt16, &[0xff, 0xff], -1.0, u32::MAX),
        (UInt32, &[1, 0, 1, 0], 65_537.0, 0x0001_0001),
        (SInt32, &(-7i32).to_le_bytes(), -7.0, (-7i32) as u32),
    ];
    for (format, bytes, f, u) in cases {
        assert_eq!(bytes.len(), format.size(), "{format:?}");
        assert_eq!(format.read_f32(bytes), f, "{format:?} {bytes:?}");
        if format.is_integer() {
            assert_eq!(format.read_u32(bytes), u, "{format:?} {bytes:?}");
        }
    }
    for (id, f) in VertexFormat::ALL.iter().enumerate() {
        assert_eq!(VertexFormat::from_u8(id as u8), Some(*f));
    }
    assert_eq!(VertexFormat::from_u8(12), None);
}

#[test]
fn layout_streams_and_views() -> TestResult {
    let ch = |stream, offset, format, dimension| ChannelInfo {
        stream,
        offset,
        format,
        dimension,
    };
    let mut channels = vec![ChannelInfo::default(); Attribute::COUNT];
    channels[0] = ch(0, 0, 0, 3); // position f32x3
    channels[1] = ch(0, 12, 1, 0x14); // normal f16x4, flag nibble set
    channels[4] = ch(1, 0, 2, 2); // uv0 unorm8x2
    channels[13] = ch(1, 2, 6, 2); // blend indices u8x2
    let layout = VertexLayout::new(&channels, 3)?;
    // Stream 0: stride 20, 60 bytes, then stream 1 starts at 64 with stride 4.
    assert_eq!(layout.byte_len(), 64 + 12);
    assert!(layout.has(Attribute::TexCoord(0)) && !layout.has(Attribute::Tangent));

    let mut data = vec![0u8; layout.byte_len()];
    for v in 0..3usize {
        let p = v * 20;
        data[p..p + 4].copy_from_slice(&(v as f32).to_le_bytes());
        data[p + 12..p + 14].copy_from_slice(&0x3c00u16.to_le_bytes());
        let q = 64 + v * 4;
        data[q..q + 4].copy_from_slice(&[255, 0, v as u8, 9]);
    }
    let verts = layout.bind(&data)?;
    let pos = verts.attribute(Attribute::Position).ok_or("no position")?;
    assert_eq!(
        pos.to_f32::<3>(),
        vec![[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]
    );
    let normal = verts.attribute(Attribute::Normal).ok_or("no normal")?;
    assert_eq!(normal.components(), 4);
    assert_eq!(normal.f32::<4>(1), [1.0, 0.0, 0.0, 0.0]);
    let uv = verts.attribute(Attribute::TexCoord(0)).ok_or("no uv")?;
    assert_eq!(uv.f32::<2>(2), [1.0, 0.0]);
    let bones = verts.attribute(Attribute::BlendIndices).ok_or("no bones")?;
    assert_eq!(bones.u32::<4>(2), [2, 9, 0, 0]);
    assert!(layout.bind(&data[..data.len() - 1]).is_err());
    Ok(())
}

#[test]
fn unknown_vertex_format_is_an_error() {
    let mut channels = vec![ChannelInfo::default(); 1];
    channels[0] = ChannelInfo {
        stream: 0,
        offset: 0,
        format: 12,
        dimension: 3,
    };
    assert!(VertexLayout::new(&channels, 1).is_err());
}

#[test]
fn alignment_is_relative_to_the_file_start() -> TestResult {
    // A 2-byte prefix puts the object off a 4-byte boundary; aligns still land on file offsets.
    let mut data = vec![0xee, 0xee];
    data.extend_from_slice(&3i32.to_le_bytes());
    data.extend_from_slice(b"abc"); // ends at 9 -> align to 12
    data.extend_from_slice(&[0; 3]);
    data.push(1); // bool at 12
    data.extend_from_slice(&[0; 3]); // align to 16
    data.extend_from_slice(&2i32.to_le_bytes());
    data.extend_from_slice(&[7, 8]); // bytes end at 22 -> align to 24
    data.extend_from_slice(&[0; 2]);
    data.extend_from_slice(&0x1234_5678u32.to_le_bytes());
    let mut c = Cursor::new(&data, 2, data.len())?;
    assert_eq!(c.string()?, "abc");
    assert_eq!(c.pos(), 12);
    assert!(c.bool()?);
    c.align()?;
    assert_eq!(c.bytes()?, &[7, 8]);
    assert_eq!(c.pos(), 24);
    assert_eq!(c.u32()?, 0x1234_5678);
    c.finish()?;
    Ok(())
}

#[test]
fn cursor_rejects_bad_lengths_and_leftovers() -> TestResult {
    let data = [0xff, 0xff, 0xff, 0x7f, 0, 0, 0, 0];
    assert!(Cursor::new(&data, 0, 8)?.bytes().is_err());
    let mut c = Cursor::new(&data, 4, 8)?;
    c.u16()?;
    assert!(c.finish().is_err());
    Ok(())
}

fn node(level: u8, type_name: &str, name: &str, byte_size: i32, meta_flag: i32) -> Node {
    Node {
        type_name: type_name.into(),
        name: name.into(),
        level,
        byte_size,
        meta_flag,
    }
}

/// This build's GameObject tree, as `rsf-assets-scan --dump-trees 1` prints it.
fn gameobject_tree() -> Vec<Node> {
    vec![
        node(0, "GameObject", "Base", -1, 0x8000),
        node(1, "vector", "m_Component", -1, 0x1000_8041),
        node(2, "Array", "Array", -1, 0x1000_4041),
        node(3, "int", "size", 4, 0x1000_0041),
        node(3, "ComponentPair", "data", 12, 0x1000_0041),
        node(4, "PPtr<Component>", "component", 12, 0x1000_0041),
        node(5, "int", "m_FileID", 4, 0x1000_0041),
        node(5, "SInt64", "m_PathID", 8, 0x1000_0041),
        node(1, "unsigned int", "m_Layer", 4, 0),
        node(1, "string", "m_Name", -1, 0x8000),
        node(2, "Array", "Array", -1, 0x4001),
        node(3, "int", "size", 4, 1),
        node(3, "char", "data", 1, 1),
        node(1, "UInt16", "m_Tag", 2, 0),
        node(1, "bool", "m_IsActive", 1, 0),
    ]
}

fn file_with(nodes: Vec<Node>, size: u32) -> SerializedFile {
    let hash = tree_hash(&nodes);
    SerializedFile {
        version: 22,
        unity_version: String::new(),
        platform: 0,
        objects: vec![Object {
            path_id: 1,
            start: 0,
            size,
            class_id: CLASS_GAMEOBJECT,
            type_index: 0,
        }],
        types: vec![TypeInfo {
            class_id: CLASS_GAMEOBJECT,
            script_type_index: -1,
            nodes,
            hash,
        }],
        script_refs: Vec::new(),
        ref_types: Vec::new(),
        externals: Vec::new(),
    }
}

#[test]
fn gameobject_typed_matches_generic_and_hash_guards() -> TestResult {
    let mut data = 2i32.to_le_bytes().to_vec();
    for (f, p) in [(0i32, 10i64), (1, -5)] {
        data.extend_from_slice(&f.to_le_bytes());
        data.extend_from_slice(&p.to_le_bytes());
    }
    data.extend_from_slice(&8u32.to_le_bytes());
    data.extend_from_slice(&2i32.to_le_bytes());
    data.extend_from_slice(b"go\0\0");
    data.extend_from_slice(&5u16.to_le_bytes());
    data.push(1);
    let sf = file_with(gameobject_tree(), data.len() as u32);
    assert_eq!(sf.types[0].hash, GameObject::HASHES[0]);

    let o = &sf.objects[0];
    let go: GameObject<'_> = read(&data, &sf, o)?;
    let v = object::read(&data, &sf, o)?;
    assert_eq!(go.name, "go");
    assert_eq!(v.get("m_Name").and_then(Value::as_str), Some("go"));
    assert_eq!(
        go.layer as i64,
        v.get("m_Layer").and_then(Value::as_i64).ok_or("layer")?
    );
    assert_eq!(go.tag, 5);
    assert!(go.is_active);
    assert_eq!(go.components[1].path_id, -5);
    let list = v
        .get("m_Component")
        .and_then(Value::as_array)
        .ok_or("components")?;
    assert!(matches!(list[1].get("component"), Some(Value::Pptr(1, -5))));

    let mut changed = gameobject_tree();
    changed[13].meta_flag = 0x4000;
    let sf = file_with(changed, data.len() as u32);
    match read::<GameObject<'_>>(&data, &sf, &sf.objects[0]) {
        Err(Error::HashMismatch { name, .. }) => assert_eq!(name, "GameObject"),
        other => return Err(format!("expected a hash mismatch, got {other:?}").into()),
    }
    assert!(matches!(
        read::<Transform>(&data, &sf, &sf.objects[0]),
        Err(Error::WrongClass { .. })
    ));
    Ok(())
}

#[test]
fn tree_hash_separates_adjacent_strings() {
    let a = [node(0, "ab", "c", 4, 0)];
    let b = [node(0, "a", "bc", 4, 0)];
    assert_ne!(tree_hash(&a), tree_hash(&b));
}
