//! Replays tools/uioracle's vectors (the install's Facepunch.Flexbox.dll run over seeded scenarios)
//! and requires every node of every pass to match bit for bit. Format: research/client/exp-ui-transpile.md § Vectors.
//! `RSF_UI_VECTORS=<file>` replays another file, `RSF_VECTORS=<src>` one scenario.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::path::PathBuf;

use rsf_flexbox::*;
use rsf_unity::mathf;
use serde_json::Value;

/// tools/uioracle's TMP stand-in (shim/Unity.TextMeshPro): the same formula, so FlexText is checked around it.
struct ShimText(HashMap<NodeId, (f32, f32)>);

impl TextMeasure for ShimText {
    fn preferred_values(&self, node: NodeId, width: f32, _height: f32) -> Vec2 {
        let (text_width, line_height) = self.0[&node];
        let w = mathf::min(text_width, width);
        let lines = if w > 0.0 { mathf::ceil(text_width / w) } else { 1.0 };
        Vec2::new(w, lines * line_height)
    }
}

fn float(v: &Value) -> f32 {
    match v {
        Value::String(s) => f32::from_bits(u32::from_str_radix(&s[2..], 16).unwrap()),
        _ => v.as_f64().unwrap() as f32,
    }
}

fn vec2(v: &Value) -> Vec2 {
    Vec2::new(float(&v[0]), float(&v[1]))
}

fn int(v: &Value) -> i32 {
    i32::try_from(v.as_i64().unwrap()).unwrap()
}

fn length(v: &Value) -> FlexLength {
    let unit = if v.get("Unit").map_or(0, int) == 1 { FlexUnit::Percent } else { FlexUnit::Pixels };
    FlexLength { has_value: v["HasValue"].as_bool().unwrap(), value: float(&v["Value"]), unit }
}

fn value(v: &Value) -> FlexValue {
    FlexValue { has_value: v["HasValue"].as_bool().unwrap(), value: float(&v["Value"]) }
}

fn align(v: &Value) -> FlexAlign {
    [FlexAlign::Start, FlexAlign::End, FlexAlign::Center, FlexAlign::Stretch][int(v) as usize]
}

fn padding(v: &Value) -> FlexPadding {
    FlexPadding { left: float(&v["left"]), right: float(&v["right"]), top: float(&v["top"]), bottom: float(&v["bottom"]) }
}

fn item_field(item: &mut ItemStyle, name: &str, v: &Value) -> bool {
    match name {
        "Basis" => item.basis = length(v),
        "Grow" => item.grow = int(v),
        "Shrink" => item.shrink = int(v),
        "AlignSelf" => item.align_self = FlexAlignSelf { has_value: v["HasValue"].as_bool().unwrap(), value: align(&v["Value"]) },
        "MinWidth" => item.min_width = length(v),
        "MaxWidth" => item.max_width = length(v),
        "MinHeight" => item.min_height = length(v),
        "MaxHeight" => item.max_height = length(v),
        _ => return false,
    }
    true
}

fn base_field(base: &mut ElementBase, name: &str, v: &Value) -> bool {
    match name {
        "OverridePreferredWidth" => base.override_preferred_width = value(v),
        "OverridePreferredHeight" => base.override_preferred_height = value(v),
        "IsAbsolute" => base.is_absolute = v.as_bool().unwrap(),
        "AutoSizeX" => base.auto_size_x = v.as_bool().unwrap(),
        "AutoSizeY" => base.auto_size_y = v.as_bool().unwrap(),
        _ => return false,
    }
    true
}

fn kind_field(kind: &mut Kind, name: &str, v: &Value) -> bool {
    if let Kind::Element(base, _) | Kind::Columns(base, _) = kind
        && base_field(base, name, v)
    {
        return true;
    }
    match (kind, name) {
        (Kind::Element(_, el), "FlexDirection") => {
            el.flex_direction = [FlexDirection::Row, FlexDirection::RowReverse, FlexDirection::Column, FlexDirection::ColumnReverse][int(v) as usize]
        }
        (Kind::Element(_, el), "JustifyContent") => {
            use FlexJustify::*;
            el.justify_content = [Start, End, Center, SpaceBetween, SpaceAround, SpaceEvenly][int(v) as usize]
        }
        (Kind::Element(_, el), "AlignItems") => el.align_items = align(v),
        (Kind::Element(_, el), "Padding") => el.padding = padding(v),
        (Kind::Element(_, el), "Gap") => el.gap = float(v),
        (Kind::Columns(_, col), "Padding") => col.padding = padding(v),
        (Kind::Columns(_, col), "HorizontalSpacing") => col.horizontal_spacing = float(v),
        (Kind::Columns(_, col), "VerticalSpacing") => col.vertical_spacing = float(v),
        (Kind::Columns(_, col), "FixedColumnCount") => col.fixed_column_count = v.as_bool().unwrap(),
        (Kind::Columns(_, col), "ColumnCount") => col.column_count = int(v),
        (Kind::Columns(_, col), "ColumnMinWidth") => col.column_min_width = int(v),
        (Kind::Columns(_, col), "VerticalFill") => col.vertical_fill = v.as_bool().unwrap(),
        (Kind::AspectRatio(aspect), "AspectRatio") => aspect.aspect_ratio = Vec2::new(float(&v["x"]), float(&v["y"])),
        _ => return false,
    }
    true
}

fn build(scenario: &Value) -> Tree {
    let mut texts = HashMap::new();
    let mut nodes = Vec::new();
    for (id, n) in scenario["pre"]["nodes"].as_array().unwrap().iter().enumerate() {
        let mut rt = RectTransform::default();
        for (name, v) in n.get("rt").and_then(Value::as_object).into_iter().flatten() {
            match name.as_str() {
                "anchorMin" => rt.anchor_min = vec2(v),
                "anchorMax" => rt.anchor_max = vec2(v),
                "pivot" => rt.pivot = vec2(v),
                "sizeDelta" => rt.size_delta = vec2(v),
                "anchoredPosition" => rt.anchored_position = vec2(v),
                "localScale" => rt.local_scale = vec2(v),
                other => panic!("rt.{other}"),
            }
        }
        let flex = n.get("t").and_then(Value::as_str).map(|t| {
            let (grow, kind) = match t {
                "FlexElement" => (0, Kind::Element(ElementBase::default(), FlexElement::default())),
                "FlexColumnsElement" => (0, Kind::Columns(ElementBase::default(), FlexColumnsElement::default())),
                "FlexAspectRatio" => (1, Kind::AspectRatio(FlexAspectRatio::default())),
                "FlexText" => (1, Kind::Text(FlexText::default())),
                other => panic!("component {other}"),
            };
            let mut flex = FlexNode { item: ItemStyle::new(grow), kind, enabled: n.get("enabled").is_none_or(|e| e.as_bool().unwrap()) };
            for (name, v) in n.get("f").and_then(Value::as_object).into_iter().flatten() {
                assert!(item_field(&mut flex.item, name, v) || kind_field(&mut flex.kind, name, v), "{t} has no field {name}");
            }
            flex
        });
        if let Some(text) = n.get("text") {
            texts.insert(id, (float(&text["w"]), float(&text["h"])));
        }
        let parent = usize::try_from(n["p"].as_i64().unwrap()).ok();
        nodes.push((parent, rt, flex, n.get("active").is_none_or(|a| a.as_bool().unwrap())));
    }
    let mut tree = Tree::new(Box::new(ShimText(texts)));
    for (parent, rt, flex, active) in nodes {
        let id = tree.add(parent, rt, flex);
        tree.nodes[id].active_self = active;
    }
    tree.activate();
    tree
}

/// uioracle's `Runner.Pass`: every layout root (absolute, or no flex parent) in hierarchy order, then one record per node.
fn pass(tree: &mut Tree) -> Vec<String> {
    for id in 0..tree.nodes.len() {
        let Some(Kind::Element(base, _) | Kind::Columns(base, _)) = tree.nodes[id].flex.as_ref().map(|f| &f.kind) else { continue };
        if tree.active_in_hierarchy(id) && (base.is_absolute || tree.flex_parent(id).is_none()) {
            tree.perform_layout(id);
        }
    }
    (0..tree.nodes.len())
        .map(|id| {
            let rt = &tree.nodes[id].rt;
            let (pref, dirty) = match tree.nodes[id].flex.as_ref().map(|f| &f.kind) {
                Some(Kind::Element(base, _) | Kind::Columns(base, _)) => ((base.pref_width, base.pref_height), base.is_dirty),
                Some(Kind::AspectRatio(aspect)) => ((aspect.preferred_width, aspect.preferred_height), true),
                Some(Kind::Text(text)) => ((text.preferred_width, text.preferred_height), text.is_dirty),
                None => ((0.0, 0.0), false),
            };
            let corner = Vec2::new(0.0, 1.0);
            let set_up = rt.pivot == corner && rt.anchor_min == corner && rt.anchor_max == corner;
            let floats = [rt.anchored_position.x, rt.anchored_position.y, rt.size_delta.x, rt.size_delta.y, pref.0, pref.1];
            let hex: String = floats.iter().map(|f| format!("{:08x}", f.to_bits())).collect();
            format!("{hex}{}{}", u8::from(dirty), u8::from(set_up))
        })
        .collect()
}

fn replay(scenario: &Value) -> Vec<Vec<String>> {
    let mut tree = build(scenario);
    let mut post = vec![pass(&mut tree)];
    for step in scenario["steps"].as_array().unwrap() {
        if let Some(size) = step.get("size") {
            tree.nodes[0].rt.size_delta = vec2(size);
        }
        for id in step.get("dirty").and_then(Value::as_array).into_iter().flatten() {
            let id = id.as_u64().unwrap() as usize;
            if tree.nodes[id].flex.is_some() {
                tree.set_layout_dirty(id, true);
            }
        }
        post.push(pass(&mut tree));
    }
    post
}

const FIELDS: [&str; 6] = ["anchoredPosition.x", "anchoredPosition.y", "sizeDelta.x", "sizeDelta.y", "prefWidth", "prefHeight"];

fn first_difference(want: &Value, got: &[Vec<String>]) -> Option<String> {
    for (p, (want_pass, got_pass)) in want.as_array().unwrap().iter().zip(got).enumerate() {
        for (n, (w, g)) in want_pass.as_array().unwrap().iter().zip(got_pass).enumerate() {
            let w = w.as_str().unwrap();
            if w == g {
                continue;
            }
            let field = (0..6).find(|i| w[i * 8..i * 8 + 8] != g[i * 8..i * 8 + 8]);
            return Some(match field {
                Some(i) => {
                    let bits = |s: &str| u32::from_str_radix(&s[i * 8..i * 8 + 8], 16).unwrap();
                    format!("pass {p} node {n} {}: vanilla {:?} ({:08x}), ours {:?} ({:08x})", FIELDS[i], f32::from_bits(bits(w)), bits(w), f32::from_bits(bits(g)), bits(g))
                }
                None => format!("pass {p} node {n} dirty/set-up flags: vanilla {}, ours {}", &w[48..], &g[48..]),
            });
        }
    }
    None
}

#[test]
fn vectors() {
    let file = std::env::var_os("RSF_UI_VECTORS").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors/ui/flexbox/FlexElementBase.PerformLayout.jsonl"),
        PathBuf::from,
    );
    let Ok(text) = std::fs::read_to_string(&file) else {
        eprintln!("SKIPPED: no {} (research/client/exp-ui-transpile.md § Vectors)", file.display());
        return;
    };
    let only = std::env::var("RSF_VECTORS").ok();
    let (mut scenarios, mut rects, mut fails) = (0, 0, Vec::new());
    for line in text.lines().filter(|l| !l.is_empty()) {
        let scenario: Value = serde_json::from_str(line).unwrap();
        let src = scenario["src"].as_str().unwrap();
        if only.as_deref().is_some_and(|o| o != src) {
            continue;
        }
        let got = replay(&scenario);
        scenarios += 1;
        rects += got.iter().map(Vec::len).sum::<usize>();
        if let Some(difference) = first_difference(&scenario["post"], &got) {
            fails.push(format!("{src}: {difference}"));
        }
    }
    eprintln!("flexbox vectors: {scenarios} scenarios, {rects} node rects, {} differ", fails.len());
    for fail in fails.iter().take(12) {
        eprintln!("  {fail}");
    }
    assert!(fails.is_empty(), "{} of {scenarios} scenarios differ from the DLL", fails.len());
    assert!(scenarios > 0, "no vector in {}", file.display());
}
