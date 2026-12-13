//! Replays tools/uioracle's prefab vectors: each names a UI prefab of the install, which is loaded again
//! through the loader, laid out at the scenario's screens and compared bit for bit with what the install's
//! DLLs gave on the exported scenario. The vectors hold install data and live under out/uiload/
//! (`sh tools/uioracle/prefab.sh`); `RSF_UI_PREFAB_VECTORS=<file>` replays another file, `RSF_VECTORS=<src>` one scenario.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod rusttext;

use std::path::PathBuf;

use rsf_uiload::compare::check;
use rsf_uiload::install::{ui_roots, with_install};
use rsf_uiload::read::Loader;
use serde_json::Value;

#[test]
fn prefab_vectors() {
    let file = std::env::var_os("RSF_UI_PREFAB_VECTORS").map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/uiload/prefab-v.jsonl"), PathBuf::from);
    let Ok(text) = std::fs::read_to_string(&file) else {
        eprintln!("SKIPPED: prefab vectors: no {} (sh tools/uioracle/prefab.sh)", file.display());
        return;
    };
    let only = std::env::var("RSF_VECTORS").ok();
    let vectors: Vec<Value> = text.lines().filter(|l| !l.is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect();
    let ran = with_install(|res, cat| {
        let mut loader = Loader::new(res);
        let found = ui_roots(res, cat, &loader);
        let (mut scenarios, mut records, mut fails) = (0, 0, Vec::new());
        for vector in &vectors {
            let src = vector["src"].as_str().unwrap();
            if only.as_deref().is_some_and(|o| o != src) {
                continue;
            }
            scenarios += 1;
            let path = src.split_once(':').unwrap().1;
            let checked = match found.find(path).map(|at| loader.load(path, at)) {
                Some(Ok(prefab)) => check(&prefab, vector),
                Some(Err(e)) => Err(format!("does not load: {e}")),
                None => Err("not in the install".to_string()),
            };
            match checked {
                Ok(n) => records += n,
                Err(difference) => fails.push(format!("{src}: {difference}")),
            }
        }
        eprintln!("prefab vectors: {scenarios} scenarios, {records} records, {} differ", fails.len());
        for fail in fails.iter().take(40) {
            eprintln!("  {fail}");
        }
        assert!(fails.is_empty(), "{} of {scenarios} prefab scenarios differ from the DLL", fails.len());
    });
    if ran.unwrap().is_none() {
        eprintln!("SKIPPED: prefab vectors: client install absent (Steam app 252490)");
    }
}
