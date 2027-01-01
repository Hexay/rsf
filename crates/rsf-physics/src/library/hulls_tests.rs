use super::*;
use crate::library::triggers::Triggers;
use crate::math::v3;
use crate::mesh::hull::planes_of;

fn wedge(length: f32) -> Result<Arc<TriMesh>, &'static str> {
    let v = vec![v3(-1.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.3, length)];
    TriMesh::new(v, &[0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3]).map(Arc::new).ok_or("mesh")
}

fn part(mesh: u32, convex: bool) -> Part {
    Part { layer: 0, exclude_layers: 0, chain: Vec::new(), shape: PartShape::Mesh { mesh, convex } }
}

/// Meshes 0 and 1 convex (1 as a stage of 0's collider), 2 not, a trigger's 3 convex.
fn library() -> Result<ColliderLibrary, &'static str> {
    let mut lib = ColliderLibrary::new("b".into(), HashMap::from([(7, vec![part(0, true)]), (8, vec![part(2, false)])]), vec![wedge(1.0)?, wedge(2.0)?, wedge(3.0)?]);
    lib.stages = HashMap::from([(7, vec![vec![0], vec![1], vec![NO_MESH]])]);
    lib.triggers = Triggers { meshes: vec![wedge(4.0)?], parts: HashMap::from([(7, vec![part(0, true)])]), ..Triggers::default() };
    Ok(lib)
}

fn cooked(d: f32) -> CookedHull {
    CookedHull { planes: vec![Plane { n: v3(0.0, 1.0, 0.0), d }], polygons: vec![3 << 16], vertices: vec![v3(1.0, 2.0, 3.0)], index: vec![0, 1, 2], extents: None, tables: None }
}

/// The same hull from a file with the GJK part.
fn with_gjk(d: f32, tables: Option<Tables>) -> CookedHull {
    CookedHull { extents: Some(v3(d, 0.5, 0.25)), tables, ..cooked(d) }
}

#[test]
fn convex_meshes_are_the_prefabs_their_stages_and_the_triggers() -> Result<(), &'static str> {
    let lib = library()?;
    let length: Vec<f32> = lib.convex_meshes().iter().map(|m| m.vertices()[3].z).collect();
    assert_eq!(length, [1.0, 2.0, 4.0]);
    Ok(())
}

#[test]
fn a_mesh_without_a_cooked_hull_keeps_our_own() -> Result<(), &'static str> {
    let lib = library()?;
    assert_eq!(lib.adopt_hulls(&CookedHulls::new()), (3, 3));
    for m in lib.convex_meshes() {
        assert_eq!(m.hull_planes(), planes_of(m.vertices()).0);
    }
    Ok(())
}

#[test]
fn a_loaded_library_takes_the_hull_file_only_when_there_is_one() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("rsf-hulls-{}", std::process::id()));
    let (path, lib) = (dir.join("c.bin"), library()?);
    lib.save(&path)?;
    let planes = |lib: &ColliderLibrary| -> Vec<Vec<Plane>> { lib.convex_meshes().iter().map(|m| m.hull_planes().to_vec()).collect() };
    let own: Vec<_> = lib.convex_meshes().iter().map(|m| planes_of(m.vertices()).0).collect();
    assert_eq!(planes(&ColliderLibrary::load(&path)?), own);
    let hulls: CookedHulls = lib.convex_meshes().iter().map(|m| (mesh_hash(m), cooked(-7.0))).collect();
    std::fs::write(ColliderLibrary::hulls_path(&path), encode("b", &hulls))?;
    assert_eq!(planes(&ColliderLibrary::load(&path)?), vec![cooked(-7.0).planes; 3]);
    std::fs::write(ColliderLibrary::hulls_path(&path), encode("other", &hulls))?;
    assert!(ColliderLibrary::load(&path).is_err());
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn what_gjk_reads_follows_the_hulls_and_a_file_without_it_still_loads() -> Result<(), Box<dyn std::error::Error>> {
    let lib = library()?;
    let tables = Tables { subdiv: 1, samples: vec![0; 6], valencies: vec![(2, 1)], adjacent: vec![7, 8, 9] };
    let key = |m: usize| mesh_hash(&lib.meshes[m]);
    let hulls = CookedHulls::from([(key(0), with_gjk(-4.0, Some(tables.clone()))), (key(1), with_gjk(-5.0, None)), (1, with_gjk(-6.0, None))]);
    let bytes = encode("b", &hulls);
    let (_, back) = decode(&bytes)?;
    assert_eq!(back, hulls);
    assert!(decode(&bytes[..bytes.len() - 1]).is_err());
    lib.adopt_hulls(&back);
    let held = lib.meshes[0].cooked().ok_or("no cooked hull")?;
    assert_eq!((held.extents, &held.tables), (v3(-4.0, 0.5, 0.25), &Some(tables)));
    assert!(lib.meshes[1].cooked().is_some_and(|c| c.tables.is_none()));

    let bare: CookedHulls = hulls.iter().map(|(k, h)| (*k, CookedHull { extents: None, tables: None, ..h.clone() })).collect();
    let old = encode("b", &bare);
    assert!(bytes.starts_with(&old), "a reader of the hulls alone finds them where they were");
    let other = library()?;
    other.adopt_hulls(&decode(&old)?.1);
    assert!(other.meshes[0].cooked().is_none() && other.meshes[0].hull_planes() == cooked(-4.0).planes);
    Ok(())
}

#[test]
fn a_written_hull_comes_back_and_goes_to_its_mesh_alone() -> Result<(), Box<dyn std::error::Error>> {
    let lib = library()?;
    let hulls = CookedHulls::from([(mesh_hash(&lib.meshes[1]), cooked(-4.0)), (mesh_hash(&lib.triggers.meshes[0]), cooked(-5.0)), (1, cooked(-6.0))]);
    let bytes = encode("b", &hulls);
    let (build, back) = decode(&bytes)?;
    assert_eq!((build.as_str(), &back), ("b", &hulls));
    assert!(decode(&bytes[..bytes.len() - 1]).is_err());
    assert_eq!(lib.adopt_hulls(&back), (1, 3));
    assert_eq!(lib.meshes[0].hull_planes(), planes_of(lib.meshes[0].vertices()).0);
    assert_eq!(lib.meshes[1].hull_planes(), cooked(-4.0).planes);
    assert_eq!(lib.triggers.meshes[0].hull_planes(), cooked(-5.0).planes);
    Ok(())
}
