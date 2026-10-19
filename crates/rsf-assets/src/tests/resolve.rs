use super::{BlockSpec, TestResult, build, pattern};
use crate::object::AssetRef;
use crate::resolve::{Library, Resolver, cab_key};
use crate::unityfs::Bundle;
use std::path::PathBuf;

fn pad(v: &mut Vec<u8>, to: usize) {
    while !v.len().is_multiple_of(to) {
        v.push(0);
    }
}

/// A tree-less SerializedFile v22 holding `objects` (path id, bytes) and `externals`.
fn serialized_file(objects: &[(i64, &[u8])], externals: &[&str]) -> Vec<u8> {
    let mut f = vec![0u8; 48];
    f[8..12].copy_from_slice(&22u32.to_be_bytes());
    f.extend_from_slice(b"6000.3.15x1\0");
    f.extend_from_slice(&19i32.to_le_bytes());
    f.push(0);
    f.extend_from_slice(&0u32.to_le_bytes());
    f.extend_from_slice(&(objects.len() as u32).to_le_bytes());
    let mut at = 0u64;
    for (path_id, bytes) in objects {
        pad(&mut f, 4);
        f.extend_from_slice(&path_id.to_le_bytes());
        f.extend_from_slice(&at.to_le_bytes());
        f.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        f.extend_from_slice(&0i32.to_le_bytes());
        at += bytes.len() as u64;
    }
    f.extend_from_slice(&0u32.to_le_bytes());
    f.extend_from_slice(&(externals.len() as u32).to_le_bytes());
    for e in externals {
        f.push(0);
        f.extend_from_slice(&[0u8; 20]);
        f.extend_from_slice(e.as_bytes());
        f.push(0);
    }
    f.extend_from_slice(&0u32.to_le_bytes());
    pad(&mut f, 16);
    let data_offset = f.len() as i64;
    objects.iter().for_each(|(_, b)| f.extend_from_slice(b));
    let size = f.len() as i64;
    f[24..32].copy_from_slice(&size.to_be_bytes());
    f[32..40].copy_from_slice(&data_offset.to_be_bytes());
    f
}

/// One stored-block bundle with the given nodes (name, bytes).
fn bundle(nodes: &[(&str, Vec<u8>)]) -> std::io::Result<Bundle<Vec<u8>>> {
    let mut data = Vec::new();
    let mut table = Vec::new();
    for (name, bytes) in nodes {
        table.push((data.len() as u64, bytes.len() as u64, *name));
        data.extend_from_slice(bytes);
    }
    let blocks = [BlockSpec { data, codec: 0 }];
    Bundle::from_bytes(build(0x243, "6000.3.15x1", &blocks, &table).file)
}

fn library() -> std::io::Result<Library<Vec<u8>>> {
    let a = serialized_file(
        &[(5, &pattern(12, 1)), (6, &pattern(8, 2))],
        &[
            "archive:/CAB-BBB/CAB-BBB",
            "library/unity default resources",
        ],
    );
    let b = serialized_file(&[(7, &pattern(20, 3))], &[]);
    Ok(Library::from_bundles(vec![
        (PathBuf::from("a.bundle"), bundle(&[("CAB-aaa", a)])?),
        (
            PathBuf::from("b.bundle"),
            bundle(&[("CAB-bbb", b), ("CAB-bbb.resS", pattern(32, 4))])?,
        ),
    ]))
}

fn r(file_id: i32, path_id: i64) -> AssetRef {
    AssetRef { file_id, path_id }
}

#[test]
fn cab_key_takes_the_archive_node_name() {
    assert_eq!(cab_key("archive:/CAB-Ab/CAB-Ab").as_deref(), Some("cab-ab"));
    assert_eq!(cab_key("library/unity default resources"), None);
    assert_eq!(cab_key("archive:/"), None);
}

#[test]
fn indexes_serialized_nodes_by_cab_name() -> TestResult {
    let lib = library()?;
    let res = Resolver::new(&lib);
    assert_eq!(res.ids().count(), 2, ".resS is not a section");
    let b = res.cab("cab-BBB").ok_or("CAB-bbb not indexed")?;
    assert_eq!(res.name(b), "CAB-bbb");
    assert_eq!(res.section(b)?.sf.objects.len(), 1);
    Ok(())
}

#[test]
fn resolves_local_and_external_refs() -> TestResult {
    let lib = library()?;
    let res = Resolver::new(&lib);
    let a = res.cab("CAB-aaa").ok_or("CAB-aaa not indexed")?;
    let b = res.cab("CAB-bbb").ok_or("CAB-bbb not indexed")?;

    let local = res.resolve(a, r(0, 6))?.ok_or("local ref")?;
    assert_eq!((local.section, local.object.path_id), (a, 6));
    assert_eq!(local.object.size, 8);

    let ext = res.resolve(a, r(1, 7))?.ok_or("external ref")?;
    assert_eq!((ext.section, ext.object.path_id), (b, 7));
    assert_eq!(ext.object.size, 20);
    Ok(())
}

#[test]
fn unresolvable_refs_are_none() -> TestResult {
    let lib = library()?;
    let res = Resolver::new(&lib);
    let a = res.cab("CAB-aaa").ok_or("CAB-aaa not indexed")?;
    assert!(res.resolve(a, r(0, 0))?.is_none(), "null");
    assert!(res.resolve(a, r(1, 99))?.is_none(), "missing object");
    assert!(res.resolve(a, r(2, 1))?.is_none(), "built-in resources");
    assert!(res.resolve(a, r(3, 1))?.is_none(), "file id past externals");
    assert!(res.resolve(a, r(-1, 1))?.is_none(), "negative file id");
    Ok(())
}
