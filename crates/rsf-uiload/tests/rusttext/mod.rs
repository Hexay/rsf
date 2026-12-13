//! Replays tmporacle's `RustText.Measure` vectors (tools/uioracle/tmp/RustTextKind.cs): the install's Rust.UI
//! texts over its real TextMeshPro. Ours: the loader's component builders, rsf-ugui's RustText and
//! rsf-flexbox's RustFlexText, measured by rsf-tmp through `rsf_uiload::text::TmpMeasure`.
//! `RSF_UI_RUSTTEXT_VECTORS=<file>` replays another file, `RSF_VECTORS=<src>` one scenario.

#[path = "../../../rsf-tmp/tests/common/mod.rs"]
#[allow(dead_code, unused_imports)]
mod tmp;

use std::collections::HashMap;
use std::path::PathBuf;

use rsf_flexbox as flex;
use rsf_ugui::{Component, Kind, RectTransform, Ui};
use rsf_uiload::assets::Tables;
use rsf_uiload::text::TmpMeasure;
use rsf_uiload::{kinds_flex, kinds_rust};
use serde_json::{Map, Value};

fn hex(values: &[f32]) -> String {
    values.iter().map(|v| format!("{:08x}", v.to_bits())).collect()
}

fn fields(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn pair(v: &Value) -> [f32; 2] {
    [tmp::float(&v[0]), tmp::float(&v[1])]
}

fn flex_text(pre: &Value, measure: TmpMeasure) -> Vec<(&'static str, String)> {
    let v = |a: [f32; 2]| flex::Vec2::new(a[0], a[1]);
    let mut tree = flex::Tree::new(Box::new(measure));
    tree.add(None, flex::RectTransform::default(), None);
    let holder = flex::RectTransform { size_delta: v(pair(&pre["holder"]["size"])), ..flex::RectTransform::default() };
    tree.add(Some(0), holder, kinds_flex::build("FlexElement", &mut fields(&pre["holder"]["f"]), true));
    let mut rt = flex::RectTransform { size_delta: v(pair(&pre["rect"])), ..flex::RectTransform::default() };
    if let Some(pivot) = pre.get("pivot") {
        rt.pivot = v(pair(pivot));
    }
    tree.add(Some(1), rt, kinds_flex::build("RustFlexText", &mut fields(&pre["rf"]), true));
    tree.activate();
    tree.perform_layout(1);
    let rect = |id: usize| {
        let rt = &tree.nodes[id].rt;
        hex(&[rt.anchored_position.x, rt.anchored_position.y, rt.size_delta.x, rt.size_delta.y])
    };
    let Some(flex::FlexNode { kind: flex::Kind::Text(text), .. }) = &tree.nodes[2].flex else { unreachable!() };
    let Some(flex::FlexNode { kind: flex::Kind::Element(base, _), .. }) = &tree.nodes[1].flex else { unreachable!() };
    let dirty = format!("{}{}", u8::from(base.is_dirty), u8::from(text.is_dirty));
    vec![("holder", rect(1)), ("text", rect(2)), ("pref", hex(&[text.preferred_width, text.preferred_height])), ("dirty", dirty)]
}

fn rust_text(pre: &Value, measure: TmpMeasure) -> Vec<(&'static str, String)> {
    let mut ui = Ui::new();
    let canvas = kinds_rust::build("Canvas", &mut Map::new(), None, &[], &Tables::default()).unwrap();
    ui.add(None, RectTransform::default(), vec![Component::new(canvas)]);
    let mut holder = RectTransform::default();
    holder.size_delta = pair(&pre["holder"]["size"]);
    ui.add(Some(0), holder, Vec::new());
    let mut rt = RectTransform::default();
    rt.size_delta = pair(&pre["rect"]);
    if let Some(pivot) = pre.get("pivot") {
        rt.pivot = pair(pivot);
    }
    let mut own = fields(&pre["rf"]);
    if let Some(margin) = pre["f"].get("m_margin") {
        own.insert("m_margin".to_owned(), margin.clone());
    }
    let mut kind = kinds_rust::build("RustText", &mut own, None, &[], &Tables::default()).unwrap();
    if let Kind::Text(text) = &mut kind {
        text.normal_spacing_offset = measure.normal_spacing_offset(2).unwrap();
    }
    let at = ui.add(Some(1), rt, vec![Component::new(kind)]);
    ui.text_measure = Some(Box::new(measure));
    ui.activate(0);
    ui.rust_text_do_auto_size(rsf_ugui::CompId { node: at, index: 0 });
    let rect = |id: usize| {
        let rt = &ui.nodes[id].rt;
        hex(&[rt.anchored_position[0], rt.anchored_position[1], rt.size_delta[0], rt.size_delta[1]])
    };
    vec![("holder", rect(1)), ("text", rect(2))]
}

/// `None`: the scenario's font tables are not on this machine.
fn first_difference(vector: &Value) -> Option<Option<String>> {
    let pre = &vector["pre"];
    let mut state = tmp::scenario::build(pre)?;
    if let Some(spacing) = pre.get("spacing") {
        let font = state.flow.current_font_asset;
        state.fonts.assets[font].source.normal_spacing_offset = tmp::float(spacing);
    }
    let measure = TmpMeasure::new(HashMap::from([(2, state)]));
    let got = if pre["class"] == "RustFlexText" { flex_text(pre, measure) } else { rust_text(pre, measure) };
    Some(got.into_iter().find(|(name, ours)| vector["post"][name] != *ours.as_str()).map(|(name, ours)| format!("{name}: vanilla {}, ours {ours}", vector["post"][name])))
}

#[test]
fn rust_text_vectors() {
    let file = std::env::var_os("RSF_UI_RUSTTEXT_VECTORS").map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors/ui/rustui/RustText.Measure.jsonl"), PathBuf::from);
    let text = std::fs::read_to_string(&file).unwrap();
    let only = std::env::var("RSF_VECTORS").ok();
    let (mut scenarios, mut skipped, mut fails) = (0, 0, Vec::new());
    for vector in text.lines().filter(|l| !l.is_empty()).map(|l| serde_json::from_str::<Value>(l).unwrap()) {
        let src = vector["src"].as_str().unwrap();
        if only.as_deref().is_some_and(|o| o != src) {
            continue;
        }
        match first_difference(&vector) {
            None => skipped += 1,
            Some(difference) => {
                scenarios += 1;
                fails.extend(difference.map(|d| format!("  {src} {}: {d}", vector["pre"]["class"])));
            }
        }
    }
    eprintln!("rust text vectors: {scenarios} scenarios, {skipped} without font tables, {} differ", fails.len());
    for fail in fails.iter().take(15) {
        eprintln!("{fail}");
    }
    assert!(fails.is_empty() && (scenarios > 0 || skipped > 0));
}
