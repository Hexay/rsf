//! A prefab vector (the scenario with the DLL's `post`) against the loader's replay of the same prefab.

use std::panic::{AssertUnwindSafe, catch_unwind};

use serde_json::Value as Json;

use crate::model::Prefab;
use crate::scenario::SCREENS;
use crate::{replay, scenario};

const LAYOUT_FIELDS: [&str; 18] = [
    "anchoredPosition.x", "anchoredPosition.y", "sizeDelta.x", "sizeDelta.y", "anchorMin.x", "anchorMin.y", "anchorMax.x", "anchorMax.y",
    "rect.x", "rect.y", "rect.width", "rect.height", "minWidth", "minHeight", "preferredWidth", "preferredHeight", "flexibleWidth", "flexibleHeight",
];
const FLEX_FIELDS: [&str; 6] = ["anchoredPosition.x", "anchoredPosition.y", "sizeDelta.x", "sizeDelta.y", "prefWidth", "prefHeight"];

/// `a/b/c` from the root, with the node's ported classes.
fn describe(prefab: &Prefab, node: usize) -> String {
    let mut names = Vec::new();
    let mut at = Some(node);
    while let Some(n) = at {
        names.push(prefab.nodes[n].name.as_str());
        at = prefab.nodes[n].parent;
    }
    names.reverse();
    let classes: Vec<&str> = prefab.nodes[node].slots().map(|c| c.class.as_str()).collect();
    format!("{node} `{}` [{}]", names.join("/"), classes.join(", "))
}

fn first_difference(want: &Json, got: &[Vec<String>], fields: &[&str], prefab: &Prefab) -> Option<String> {
    let want = want.as_array()?;
    if want.len() != got.len() {
        return Some(format!("vanilla has {} passes, ours {}", want.len(), got.len()));
    }
    for (p, (want_pass, got_pass)) in want.iter().zip(got).enumerate() {
        let want_pass = want_pass.as_array()?;
        if want_pass.len() != got_pass.len() {
            return Some(format!("pass {p}: vanilla has {} records, ours {}", want_pass.len(), got_pass.len()));
        }
        for (n, (w, g)) in want_pass.iter().zip(got_pass).enumerate() {
            let w = w.as_str()?;
            if w == g {
                continue;
            }
            let bits = |s: &str, i: usize| s.get(i * 8..i * 8 + 8).and_then(|h| u32::from_str_radix(h, 16).ok());
            let what = match (0..fields.len()).find(|&i| bits(w, i) != bits(g, i)) {
                Some(i) => {
                    let (w, g) = (bits(w, i).unwrap_or(0), bits(g, i).unwrap_or(0));
                    format!("{}: vanilla {:?} ({w:08x}), ours {:?} ({g:08x})", fields[i], f32::from_bits(w), f32::from_bits(g))
                }
                None => format!("flags: vanilla {}, ours {}", &w[fields.len() * 8..], &g[fields.len() * 8..]),
            };
            return Some(format!("pass {p} node {} {what}", describe(prefab, n)));
        }
    }
    None
}

/// `Prefab.Graphics`: the first draw that differs, by the part of its record.
fn draw_difference(want: &Json, got: &[String], prefab: &Prefab) -> Option<String> {
    const PARTS: [&str; 8] = ["node", "texture", "clip", "vertex count", "indices", "positions", "colors", "uv0"];
    let want = want.as_array()?;
    for (w, g) in want.iter().filter_map(Json::as_str).zip(got) {
        if w == g {
            continue;
        }
        let part = w.split(';').zip(g.split(';')).position(|(w, g)| w != g).unwrap_or(usize::MAX);
        let node = |s: &str| s.split(';').next().and_then(|n| n.parse::<usize>().ok()).filter(|&n| n < prefab.nodes.len());
        let name = node(w).map_or_else(|| "?".to_string(), |n| describe(prefab, n));
        return Some(match node(g) == node(w) {
            true => format!("draw of node {name}: {} differs", PARTS.get(part).copied().unwrap_or("a later stream")),
            false => format!("vanilla draws node {name} where ours draws node {}", node(g).map_or_else(|| "?".to_string(), |n| describe(prefab, n))),
        });
    }
    (want.len() != got.len()).then(|| format!("vanilla draws {} renderers, ours {}", want.len(), got.len()))
}

/// The records compared, or how the replay differs from the vector's `post`.
pub fn check(prefab: &Prefab, vector: &Json) -> Result<usize, String> {
    let graphics = vector["fn"] == "Prefab.Graphics";
    let transition = vector["fn"] == "FlexTransition.SwitchState";
    let flex = transition || vector["fn"] == "FlexElementBase.PerformLayout";
    let fresh = if graphics {
        scenario::graphics(prefab)
    } else if transition {
        scenario::transition(prefab)
    } else if flex {
        scenario::flex(prefab)
    } else {
        scenario::layout(prefab)
    };
    if fresh["pre"] != vector["pre"] {
        return Err("the vector is stale: the loader exports another scenario now (sh tools/uioracle/prefab.sh)".to_string());
    }
    let ran = catch_unwind(AssertUnwindSafe(|| {
        if graphics {
            let draws = replay::graphics(prefab, SCREENS[0]);
            assert!(draws == replay::graphics(prefab, SCREENS[0]), "the draw list is not deterministic");
            (vec![draws], 0)
        } else if transition {
            (replay::transition(prefab, SCREENS[0]), 0)
        } else if flex {
            (replay::flex(prefab, &SCREENS), 0)
        } else {
            replay::layout(prefab, &SCREENS)
        }
    }));
    let (got, logged) = ran.map_err(|panic| {
        let text = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied());
        format!("ours panicked: {}", text.unwrap_or("?"))
    })?;
    if logged != 0 {
        return Err("ours threw where the DLL did not".to_string());
    }
    if graphics {
        return draw_difference(&vector["post"][0], &got[0], prefab).map_or(Ok(got[0].len()), Err);
    }
    match first_difference(&vector["post"], &got, if flex { &FLEX_FIELDS } else { &LAYOUT_FIELDS }, prefab) {
        Some(difference) => Err(difference),
        None => Ok(got.iter().map(Vec::len).sum()),
    }
}
