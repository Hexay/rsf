//! Replays tools/uioracle's vectors (the install's UnityEngine.UI.dll run over seeded scenarios) and
//! requires every record to match bit for bit. Format: docs/client/UI-PORT.md § Vectors.
//! `RSF_UI_VECTORS=<file>` replays another layout file, `RSF_UI_RUST_VECTORS=<file>` another
//! RustLayout file, `RSF_UI_SCALER_VECTORS=<file>` another scaler file, `RSF_VECTORS=<src>` one scenario.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::PathBuf;

use serde_json::Value;

const FIELDS: [&str; 18] = [
    "anchoredPosition.x", "anchoredPosition.y", "sizeDelta.x", "sizeDelta.y", "anchorMin.x", "anchorMin.y", "anchorMax.x", "anchorMax.y",
    "rect.x", "rect.y", "rect.width", "rect.height", "minWidth", "minHeight", "preferredWidth", "preferredHeight", "flexibleWidth", "flexibleHeight",
];

fn float_difference(names: &[&str], w: &str, g: &str) -> Option<String> {
    let i = (0..names.len()).find(|i| w[i * 8..i * 8 + 8] != g[i * 8..i * 8 + 8])?;
    let bits = |s: &str| u32::from_str_radix(&s[i * 8..i * 8 + 8], 16).unwrap();
    Some(format!("{}: vanilla {:?} ({:08x}), ours {:?} ({:08x})", names[i], f32::from_bits(bits(w)), bits(w), f32::from_bits(bits(g)), bits(g)))
}

/// `nodes`: how many leading records of a pass are node records; the rest are a kind's own (state, events).
fn first_difference(want: &Value, got: &[Vec<String>], nodes: usize) -> Option<String> {
    for (p, (want_pass, got_pass)) in want.as_array().unwrap().iter().zip(got).enumerate() {
        let want_pass = want_pass.as_array().unwrap();
        if want_pass.len() != got_pass.len() {
            return Some(format!("pass {p}: vanilla has {} records, ours {}", want_pass.len(), got_pass.len()));
        }
        for (n, (w, g)) in want_pass.iter().zip(got_pass).enumerate() {
            let w = w.as_str().unwrap();
            if w == g {
                continue;
            }
            if n >= nodes {
                return Some(format!("pass {p} record {} past the nodes: vanilla {w}, ours {g}", n - nodes));
            }
            let what = float_difference(&FIELDS, w, g).unwrap_or_else(|| format!("enabled flags: vanilla {}, ours {}", &w[144..], &g[144..]));
            return Some(format!("pass {p} node {n} {what}"));
        }
    }
    None
}

/// The first record that differs, down to the stream (`;`-separated) and the character in it.
fn stream_difference(want: &Value, got: &[Vec<String>]) -> Option<String> {
    for (p, (want_pass, got_pass)) in want.as_array().unwrap().iter().zip(got).enumerate() {
        let want_pass = want_pass.as_array().unwrap();
        if want_pass.len() != got_pass.len() {
            return Some(format!("pass {p}: vanilla has {} records, ours {}", want_pass.len(), got_pass.len()));
        }
        for (n, (w, g)) in want_pass.iter().zip(got_pass).enumerate() {
            let w = w.as_str().unwrap();
            if w == g {
                continue;
            }
            let (ws, gs): (Vec<&str>, Vec<&str>) = (w.split(';').collect(), g.split(';').collect());
            let Some(part) = (0..ws.len().min(gs.len())).find(|&i| ws[i] != gs[i]) else {
                return Some(format!("pass {p} record {n}: vanilla has {} streams, ours {}", ws.len(), gs.len()));
            };
            let at = ws[part].bytes().zip(gs[part].bytes()).position(|(a, b)| a != b).unwrap_or(0);
            let cut = |s: &str| s[at.saturating_sub(at % 8).min(s.len())..].chars().take(40).collect::<String>();
            return Some(format!("pass {p} record {n} stream {part} at {at} (of {} / {}): vanilla {} ours {}", ws[part].len(), gs[part].len(), cut(ws[part]), cut(gs[part])));
        }
    }
    None
}

fn scenarios(var: &str, name: &str) -> Vec<Value> {
    let file = std::env::var_os(var).map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors/ui").join(name), PathBuf::from);
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let only = std::env::var("RSF_VECTORS").ok();
    let all: Vec<Value> = text.lines().filter(|l| !l.is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect();
    assert!(!all.is_empty(), "no vector in {}", file.display());
    all.into_iter().filter(|s| only.as_deref().is_none_or(|o| o == s["src"].as_str().unwrap())).collect()
}

fn report(what: &str, scenarios: usize, records: usize, fails: &[String]) {
    eprintln!("{what} vectors: {scenarios} scenarios, {records} records, {} differ", fails.len());
    for fail in fails.iter().take(12) {
        eprintln!("  {fail}");
    }
    assert!(fails.is_empty(), "{} of {scenarios} scenarios differ from the DLL", fails.len());
}

#[test]
fn layout_vectors() {
    layout("ugui layout", "RSF_UI_VECTORS", "ugui/LayoutRebuilder.Rebuild.jsonl");
}

#[test]
fn rust_layout_vectors() {
    layout("Rust.UI layout", "RSF_UI_RUST_VECTORS", "rustui/RustLayout.DoLayout.jsonl");
}

#[test]
fn rust_layout_order_vectors() {
    layout("Rust.UI layout order", "RSF_UI_ORDER_VECTORS", "rustui/RustLayoutOrder.ApplyOrder.jsonl");
}

#[test]
fn control_vectors() {
    check("ugui control", "RSF_UI_CONTROL_VECTORS", "ugui/Slider.Set.jsonl", common::controls::replay);
}

#[test]
fn scroll_vectors() {
    check("ugui scroll", "RSF_UI_SCROLL_VECTORS", "ugui/ScrollRect.LateUpdate.jsonl", common::scroll::replay);
}

#[test]
fn select_vectors() {
    check("ugui select", "RSF_UI_SELECT_VECTORS", "ugui/Selectable.DoStateTransition.jsonl", common::select::replay);
}

#[test]
fn events_vectors() {
    check("ugui events", "RSF_UI_EVENTS_VECTORS", "ugui/EventSystem.SetSelectedGameObject.jsonl", common::events::replay);
}

#[test]
fn drag_vectors() {
    check("ugui drag", "RSF_UI_DRAG_VECTORS", "ugui/ScrollRect.OnDrag.jsonl", common::events::replay);
}

#[test]
fn writes_vectors() {
    check("Rust.UI writes", "RSF_UI_WRITES_VECTORS", "rustui/RustControl.ApplyStyles.jsonl", common::writes::replay);
}

#[test]
fn writes_tween_vectors() {
    check("Rust.UI tween writes", "RSF_UI_WRITES_TWEEN_VECTORS", "rustui/RustButton.ApplyStyle.jsonl", common::writes::replay);
}

#[test]
fn mesh_vectors() {
    let all = scenarios("RSF_UI_MESH_VECTORS", "ugui/Graphic.DoMeshGeneration.jsonl");
    let (mut records, mut fails) = (0, Vec::new());
    for scenario in &all {
        let src = scenario["src"].as_str().unwrap();
        let (got, logged) = common::mesh::replay(scenario);
        records += got.iter().map(Vec::len).sum::<usize>();
        if logged {
            fails.push(format!("{src}: logged where the DLL did not"));
        } else if let Some(difference) = stream_difference(&scenario["post"], &got) {
            fails.push(format!("{src}: {difference}"));
        }
    }
    report("ugui mesh", all.len(), records, &fails);
}

#[test]
fn clip_vectors() {
    let all = scenarios("RSF_UI_CLIP_VECTORS", "ugui/RectMask2D.PerformClipping.jsonl");
    let (mut records, mut fails) = (0, Vec::new());
    for scenario in &all {
        let got = common::clip::replay(scenario);
        records += got.iter().map(Vec::len).sum::<usize>();
        if let Some(difference) = stream_difference(&scenario["post"], &got) {
            fails.push(format!("{}: {difference}", scenario["src"].as_str().unwrap()));
        }
    }
    report("ugui clip", all.len(), records, &fails);
}

#[test]
fn graphic_vectors() {
    check_streams("ugui graphic", "RSF_UI_GRAPHIC_VECTORS", "ugui/Graphic.Rebuild.jsonl", common::graphic::replay);
}

#[test]
fn mask_vectors() {
    check_streams("ugui mask", "RSF_UI_MASK_VECTORS", "ugui/Mask.GetModifiedMaterial.jsonl", common::mask::replay);
}

/// `check` for kinds whose records are `;`-separated streams.
fn check_streams(what: &str, var: &str, name: &str, replay: fn(&Value) -> (Vec<Vec<String>>, rsf_ugui::Ui)) {
    let all = scenarios(var, name);
    let (mut records, mut fails) = (0, Vec::new());
    for scenario in &all {
        let src = scenario["src"].as_str().unwrap();
        let (got, ui) = replay(scenario);
        records += got.iter().map(Vec::len).sum::<usize>();
        if ui.logged_exceptions != 0 {
            fails.push(format!("{src}: logged where the DLL did not"));
        } else if let Some(difference) = stream_difference(&scenario["post"], &got) {
            fails.push(format!("{src}: {difference}"));
        }
    }
    report(what, all.len(), records, &fails);
}

#[test]
fn tween_vectors() {
    let all = scenarios("RSF_UI_TWEEN_VECTORS", "leantween/LeanTween.update.jsonl");
    let (mut records, mut fails) = (0, Vec::new());
    for scenario in &all {
        let got = common::tween::replay(scenario);
        records += got.iter().map(Vec::len).sum::<usize>();
        if let Some(difference) = stream_difference(&scenario["post"], &got) {
            fails.push(format!("{}: {difference}", scenario["src"].as_str().unwrap()));
        }
    }
    report("LeanTween update", all.len(), records, &fails);
}

fn layout(what: &str, var: &str, name: &str) {
    check(what, var, name, common::replay);
}

fn check(what: &str, var: &str, name: &str, replay: fn(&Value) -> (Vec<Vec<String>>, rsf_ugui::Ui)) {
    let all = scenarios(var, name);
    let (mut records, mut fails) = (0, Vec::new());
    for scenario in &all {
        let src = scenario["src"].as_str().unwrap();
        let (got, ui) = replay(scenario);
        records += got.iter().map(Vec::len).sum::<usize>();
        if ui.logged_exceptions != 0 {
            fails.push(format!("{src}: threw where the DLL did not"));
        } else if let Some(difference) = first_difference(&scenario["post"], &got, ui.nodes.len()) {
            fails.push(format!("{src}: {difference}"));
        }
    }
    report(what, all.len(), records, &fails);
}

#[test]
fn call_vectors() {
    let all = scenarios("RSF_UI_CALL_VECTORS", "ugui/ScrollRect.InternalCalculateOffset.jsonl");
    let (mut records, mut fails) = (0, Vec::new());
    for scenario in &all {
        let got = common::calls::replay(scenario);
        records += got.len();
        let want = scenario["post"][0].as_array().unwrap();
        assert_eq!(want.len(), got.len());
        if let Some((n, (w, g))) = want.iter().zip(&got).enumerate().find(|(_, (w, g))| w.as_str() != Some(g.as_str())) {
            fails.push(format!("{}: call {n} {}: vanilla {}, ours {g}", scenario["src"].as_str().unwrap(), scenario["pre"]["calls"][n]["m"], w.as_str().unwrap()));
        }
    }
    report("ugui static call", all.len(), records, &fails);
}

#[test]
fn scaler_vectors() {
    let all = scenarios("RSF_UI_SCALER_VECTORS", "ugui/CanvasScaler.Handle.jsonl");
    let (mut records, mut fails) = (0, Vec::new());
    for scenario in &all {
        let got = common::scaler::replay(scenario);
        records += got.len();
        let want = scenario["post"].as_array().unwrap();
        assert_eq!(want.len(), got.len());
        let difference = want.iter().zip(&got).enumerate().find_map(|(p, (w, g))| Some(format!("record {p} {}", float_difference(&["scaleFactor", "referencePixelsPerUnit"], w.as_str().unwrap(), g)?)));
        if let Some(difference) = difference {
            fails.push(format!("{}: {difference}", scenario["src"].as_str().unwrap()));
        }
    }
    report("canvas scaler", all.len(), records, &fails);
}
