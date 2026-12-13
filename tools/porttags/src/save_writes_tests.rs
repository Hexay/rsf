//! data/vectors/save-writes.tsv against the vectors: each row names a decompiled site of the schema's build and
//! a leaf some vector of its fn changes. A row that stops matching fails here instead of going stale.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use rsf_vectors::evidence::{changed_leaves, under};
use rsf_vectors::proto::{DEFAULT_SCHEMA, Schema};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every `<fn>.jsonl` under data/vectors.
fn files_of(dir: &Path, f: &str, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().filter_map(Result::ok) {
        let p = e.path();
        if p.is_dir() {
            files_of(&p, f, out);
        } else if p.file_name().is_some_and(|n| n.to_str() == Some(&format!("{f}.jsonl"))) {
            out.push(p);
        }
    }
}

fn changes(schema: &Schema, f: &str, leaf: &str) -> bool {
    let mut files = Vec::new();
    files_of(&root().join("data/vectors"), f, &mut files);
    files.iter().flat_map(|p| rsf_vectors::format::load(p).unwrap()).any(|v| {
        v.post.nodes.iter().any(|post| {
            let pre = post.id.and_then(|id| v.pre.node(id));
            pre.and_then(|pre| changed_leaves(schema, pre, post)).is_some_and(|c| c.iter().any(|k| under(k, leaf)))
        })
    })
}

#[test]
fn every_save_write_row_names_its_site_and_a_leaf_a_vector_changes() {
    let text = std::fs::read_to_string(root().join("data/vectors/save-writes.tsv")).unwrap();
    let build = text.lines().next().and_then(|l| l.strip_prefix("# build ")).expect("first line `# build <n>`");
    assert!(DEFAULT_SCHEMA.contains(build), "save-writes.tsv is for build {build}, the schema is {DEFAULT_SCHEMA}: re-read each site");
    let schema = Schema::load(&root().join(DEFAULT_SCHEMA)).unwrap();
    let rows: Vec<Vec<&str>> = text.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
    assert!(!rows.is_empty());
    for r in rows {
        let [f, leaf, site, _how] = r[..] else { panic!("not fn, leaf, site, how: {r:?}") };
        let line = site.split_once(".cs:").map(|(_, n)| n.parse::<u32>());
        assert!(matches!(line, Some(Ok(_))), "{f}: site {site} isn't <Type>.cs:<line>");
        assert!(changes(&schema, f, leaf), "{f}: no vector changes {leaf}: drop the row or fix the leaf");
    }
}

#[test]
fn a_leaf_no_vector_changes_is_caught() {
    let schema = Schema::load(&root().join(DEFAULT_SCHEMA)).unwrap();
    assert!(changes(&schema, "BasePlayer.Heal", "baseCombat.health"));
    assert!(!changes(&schema, "BasePlayer.Heal", "baseEntity.pos"));
}
