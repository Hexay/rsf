use std::path::{Path, PathBuf};

use rsf_server::truth::per_world::{FILES, missing};

#[test]
fn per_world_missing_names_each_absent_file() {
    let dir: PathBuf = std::env::temp_dir().join(format!("rsf-server-{}-per-world", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let names = |size, seed| missing(&dir, size, seed).into_iter().map(|(file, _)| file).collect::<Vec<_>>();
    let all: Vec<String> = FILES.iter().filter(|f| f.0 != "shore").map(|(stem, ext, _)| format!("{stem}.3000.7.{ext}")).collect();
    assert_eq!(names(3000, 7), all, "the shore comes from the map file alone");
    for file in all.iter().filter(|f| !f.starts_with("mapspawn") && !f.starts_with("cargo")) {
        std::fs::write(dir.join(file), "").unwrap();
    }
    assert_eq!(names(3000, 7), ["mapspawn.3000.7.json", "cargo.3000.7.json"]);
    assert_eq!(names(3000, 8), all.iter().map(|f| f.replace(".7.", ".8.")).collect::<Vec<_>>(), "another seed's files do not count");
    std::fs::write(dir.join("mapprefabs.json"), "").unwrap();
    assert_eq!(names(3000, 7), ["cargo.3000.7.json"], "the map's entities are worked out");
    assert_eq!(names(3000, 8).len(), all.len() - 2);
    std::fs::write(dir.join("mapscene.json"), "").unwrap();
    assert_eq!(names(3000, 8).len(), all.len() - 8, "so are its spawn groups, radiation, monuments, safe zones, power access points and spawn points");
    std::fs::write(dir.join("validbounds.json"), "").unwrap();
    assert_eq!(names(3000, 8).len(), all.len() - 9, "any map's bounds do");
    std::fs::write(dir.join("cargoprefabs.json"), "").unwrap();
    assert_eq!(names(3000, 7), [""; 0], "the cargo ship's path is worked out");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "needs out/truth"]
fn per_world_the_dumped_worlds_lack_nothing() {
    let truth = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/truth/26139947");
    for (size, seed) in [(1000, 12345), (2000, 2026)] {
        assert_eq!(missing(&truth, size, seed), []);
    }
}
