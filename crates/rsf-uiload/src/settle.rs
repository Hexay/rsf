//! After the read: component references get their slot, and every ported component's fields are cut down to
//! what its port reads.

use serde_json::{Value as Json, json};

use crate::fields::Fields;
use crate::model::{Port, Prefab};
use crate::{kinds, kinds_flex, kinds_rust};

/// `{"$c": [node, index]}` → `[node, slot]`, or -1 when the target is not a `Port::Ui` component.
fn slots(v: &mut Json, slot: &[Vec<Option<usize>>], dropped: &mut usize) {
    match v {
        Json::Array(a) => a.iter_mut().for_each(|v| slots(v, slot, dropped)),
        Json::Object(m) => {
            let target = m.get("$c").and_then(Json::as_array).map(|c| (c[0].as_u64().unwrap_or(0) as usize, c[1].as_u64().unwrap_or(0) as usize));
            match target {
                Some((n, i)) => match slot[n][i] {
                    Some(s) => *v = json!([n, s]),
                    None => {
                        *dropped += 1;
                        *v = json!(-1);
                    }
                },
                None => m.values_mut().for_each(|v| slots(v, slot, dropped)),
            }
        }
        _ => {}
    }
}

pub fn settle(prefab: &mut Prefab) {
    let slot: Vec<Vec<Option<usize>>> = prefab
        .nodes
        .iter()
        .map(|n| {
            let mut next = 0;
            let ui = n.comps.iter().map(|c| c.port == Port::Ui);
            ui.map(|ui| {
                next += usize::from(ui);
                ui.then(|| next - 1)
            })
            .collect()
        })
        .collect();
    let mut dropped = 0;
    for comp in prefab.nodes.iter_mut().flat_map(|n| &mut n.comps) {
        comp.fields.values_mut().for_each(|v| slots(v, &slot, &mut dropped));
    }
    if dropped > 0 {
        *prefab.stats.refs.entry("component of an unported class (null in the tree)".to_string()).or_default() += dropped;
    }
    let classes = kinds_rust::classes(prefab);
    for comp in prefab.nodes.iter_mut().flat_map(|n| &mut n.comps) {
        if matches!(comp.class.as_str(), "RustText" | "RustIcon" | "FlexText") {
            comp.text = Some(kinds_rust::text_shim(&comp.fields));
        }
        match comp.port {
            Port::Ui => {
                kinds_rust::build(&comp.class, &mut comp.fields, comp.text, &classes);
            }
            Port::Scaler => {
                let mut f = Fields::new(&mut comp.fields, &classes);
                kinds::scaler(&mut f);
                f.finish();
            }
            Port::Flex => {
                kinds_flex::build(&comp.class, &mut comp.fields, comp.enabled);
            }
            Port::Implicit | Port::Opaque => {}
        }
    }
    for style in &mut prefab.styles {
        kinds_rust::style(style);
    }
}
