//! Replays tools/uioracle/tmp's vectors (the install's Unity.TextMeshPro.dll laying seeded scenarios out)
//! and requires every record to match bit for bit — docs/client/UI-PORT.md § TextMeshPro.
//! `RSF_TMP_VECTORS=<file>` replays another file, `RSF_VECTORS=<src>` one scenario,
//! `RSF_TMP_SKIP=mesh,pref` leaves record groups out, `RSF_TMP_SHOW=<n>` lists more than 15 differing scenarios.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::PathBuf;

use common::record::{self, CHAR, LINE, STATE, VERTEX};
use common::scenario;
use serde_json::Value;

fn hex_difference(names: &[&str], width: usize, w: &str, g: &str) -> String {
    if w.len() != g.len() {
        return format!("vanilla has {} values, ours {}", w.len() / 8, g.len() / 8);
    }
    let Some(i) = (0..w.len() / 8).find(|i| w[i * 8..i * 8 + 8] != g[i * 8..i * 8 + 8]) else {
        return "tail differs".to_owned();
    };
    let bits = |s: &str| u32::from_str_radix(&s[i * 8..i * 8 + 8], 16).unwrap();
    let name = names.get(i % width).copied().unwrap_or("?");
    format!("#{} {name}: vanilla {:?} ({:08x}), ours {:?} ({:08x})", i / width, f32::from_bits(bits(w)), bits(w), f32::from_bits(bits(g)), bits(g))
}

fn list_difference(what: &str, names: &[&str], want: &Value, got: &[String]) -> Option<String> {
    let want = want.as_array().unwrap();
    if want.len() != got.len() {
        return Some(format!("{what}: vanilla has {} records, ours {}", want.len(), got.len()));
    }
    let (i, w, g) = want.iter().zip(got).enumerate().map(|(i, (w, g))| (i, w.as_str().unwrap(), g)).find(|(_, w, g)| w != g)?;
    Some(format!("{what} {i} {}", hex_difference(names, names.len(), w, g)))
}

fn first_difference(scenario: &Value, skip: &str) -> Option<Result<String, ()>> {
    let (pre, want) = (&scenario["pre"], &scenario["post"]);
    let Some(mut state) = scenario::build(pre) else {
        return Some(Err(()));
    };
    state.rebuild();
    let got = record::post(&state);
    let n: Vec<i32> = want["n"].as_array().unwrap().iter().map(common::int).collect();
    if n != got.n {
        return Some(Ok(format!("counts (characters, spaces, words, links, lines, pages, materials): vanilla {n:?}, ours {:?}", got.n)));
    }
    let word = ["firstCharacterIndex", "lastCharacterIndex", "characterCount"];
    let link = ["hashCode", "linkIdFirstCharacterIndex", "linkIdLength", "linkTextfirstCharacterIndex", "linkTextLength"];
    let page = ["firstCharacterIndex", "lastCharacterIndex", "ascender", "baseLine", "descender"];
    let mut difference = (want["state"].as_str().unwrap() != got.state).then(|| format!("state {}", hex_difference(&STATE, STATE.len(), want["state"].as_str().unwrap(), &got.state)));
    difference = difference
        .or_else(|| list_difference("char", &CHAR[..47], &want["chars"], &got.chars))
        .or_else(|| list_difference("line", &LINE, &want["lines"], &got.lines))
        .or_else(|| list_difference("word", &word, &want["words"], &got.words))
        .or_else(|| list_difference("link", &link, &want["links"], &got.links))
        .or_else(|| list_difference("page", &page, &want["pages"], &got.pages));
    if difference.is_none() && !skip.contains("mesh") {
        let meshes = want["mesh"].as_array().unwrap();
        difference = meshes.iter().zip(&got.mesh).enumerate().find(|(_, (w, g))| w.as_str().unwrap() != *g).map(|(m, (w, g))| format!("mesh {m} vertex {}", hex_difference(&VERTEX, VERTEX.len(), w.as_str().unwrap(), g)));
    }
    if difference.is_none() && !skip.contains("pref") {
        let mut prefs = vec![record::pair(state.get_preferred_values()), record::pair(state.get_rendered_values())];
        prefs.extend(scenario::queries(pre).iter().map(|q| record::pair(state.get_preferred_values_in(q.x, q.y))));
        difference = list_difference("preferred", &["x", "y"], &want["pref"], &prefs);
    }
    difference.map(Ok)
}

fn replay(file: PathBuf) {
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let only = std::env::var("RSF_VECTORS").ok();
    let skip = std::env::var("RSF_TMP_SKIP").unwrap_or_default();
    let (mut scenarios, mut characters, mut skipped, mut fails) = (0, 0, 0, Vec::new());
    for line in text.lines().filter(|l| !l.is_empty()) {
        let scenario: Value = serde_json::from_str(line).unwrap();
        let src = scenario["src"].as_str().unwrap();
        if only.as_deref().is_some_and(|o| o != src) {
            continue;
        }
        let outcome = std::panic::catch_unwind(|| first_difference(&scenario, &skip)).unwrap_or_else(|_| Some(Ok("panicked".to_owned())));
        match outcome {
            Some(Err(())) => skipped += 1,
            Some(Ok(difference)) => fails.push(format!("{src}: {difference}")),
            None => {}
        }
        scenarios += 1;
        characters += scenario["post"]["chars"].as_array().unwrap().len();
    }
    eprintln!("tmp text vectors: {scenarios} scenarios, {characters} characters, {} differ, {skipped} skipped (font tables not on this machine)", fails.len());
    let show = std::env::var("RSF_TMP_SHOW").ok().and_then(|n| n.parse().ok()).unwrap_or(15);
    for fail in fails.iter().take(show) {
        eprintln!("  {fail}");
    }
    assert!(scenarios > 0, "no vector in {}", file.display());
    assert!(fails.is_empty(), "{} of {scenarios} scenarios differ from the DLL", fails.len());
}

#[test]
fn text_vectors() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors/ui/tmp");
    match std::env::var_os("RSF_TMP_VECTORS") {
        Some(file) => replay(PathBuf::from(file)),
        None => replay(root.join("TMP_Text.GenerateTextMesh.jsonl")),
    }
}
