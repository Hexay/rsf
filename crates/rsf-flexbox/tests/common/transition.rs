//! uioracle's `transition` scenarios (TransitionGen / TransitionKind): FlexTransitions over a flex scene.

use rsf_flexbox::*;
use serde_json::Value;

use super::{apply, build, float, int, pass};

fn color(v: Option<&Value>) -> [f32; 4] {
    v.map_or([0.0; 4], |c| ["r", "g", "b", "a"].map(|k| float(&c[k])))
}

fn hex(values: &[f32]) -> String {
    values.iter().map(|f| format!("{:08x}", f.to_bits())).collect()
}

fn definition(v: &Value) -> Definition {
    let f = &v["f"];
    let curve = f.get("Curve").map(|keys| keys.as_array().unwrap().iter().map(|k| [0, 1, 2, 3].map(|i| float(&k[i]))).collect());
    Definition {
        property: int(&f["Property"]),
        object: usize::try_from(v["o"].as_i64().unwrap()).ok(),
        from_float: float(&f["FromFloat"]),
        to_float: float(&f["ToFloat"]),
        from_color: color(f.get("FromColor")),
        to_color: color(f.get("ToColor")),
        duration: float(&f["Duration"]),
        ease: int(&f["Ease"]),
        curve,
    }
}

/// `TransitionKind.Do`
fn op(ts: &mut Transitions, enabled: &mut [bool], trace: &mut Vec<String>, op: &Value) {
    let t = op[0].as_u64().unwrap() as usize;
    let flag = |i: usize| op[i].as_bool().unwrap();
    match op[1].as_str().unwrap() {
        "enabled" => {
            if enabled[t] != flag(2) {
                enabled[t] = flag(2);
                if flag(2) { ts.on_enable(t) } else { ts.on_disable(t) }
            }
        }
        "time" => trace.push(format!("T{}", hex(&[ts.transition_time(t)]))),
        "SwitchState2" => ts.switch_state(t, flag(2), flag(3)),
        "SwitchState" => ts.switch_state_animated(t, flag(2)),
        "ToggleState" => ts.toggle_state(t),
        "PlayOneOff" => ts.play_one_off(t),
        other => panic!("op {other}"),
    }
}

/// `TransitionKind.Pass`
fn record(ts: &mut Transitions, trace: &mut Vec<String>) -> Vec<String> {
    let mut record = pass(&mut ts.tree);
    for id in 0..ts.tree.nodes.len() {
        let mut s = format!("p{}", hex(&ts.local_scale(id)));
        if let Some(FlexNode { item, kind: Kind::Element(_, el), .. }) = &ts.tree.nodes[id].flex {
            let p = el.padding;
            s += &hex(&[p.left, p.right, p.top, p.bottom, el.gap, item.min_width.value, item.min_height.value, item.max_width.value, item.max_height.value]);
        }
        if let Some(FlexNode { kind: Kind::Text(..), .. }) = &ts.tree.nodes[id].flex {
            s += &hex(&ts.text_color(id));
        }
        record.push(s);
    }
    for t in &ts.list {
        record.push(format!("t{}{}{}", u8::from(t.current_state), u8::from(t.has_switched_state), t.pending_ids.len()));
    }
    record.push(if ts.lean_tween.initialized() { format!("s{}:{}", ts.lean_tween.tween_max_search, ts.lean_tween.tweens_running()) } else { "s-".to_string() });
    record.append(trace);
    record
}

pub fn replay(scenario: &Value) -> Vec<Vec<String>> {
    let mut ts = Transitions::new(build(scenario, None));
    for t in scenario["pre"]["transitions"].as_array().unwrap() {
        let transitions = t["defs"].as_array().unwrap().iter().map(definition).collect();
        ts.list.push(FlexTransition { transitions, play_on_awake: t["play"].as_bool().unwrap(), ..FlexTransition::default() });
    }
    for t in 0..ts.list.len() {
        ts.awake(t);
        ts.on_enable(t);
    }
    let mut enabled = vec![true; ts.list.len()];
    let mut trace = Vec::new();
    let mut post = vec![record(&mut ts, &mut trace)];
    for step in scenario["steps"].as_array().unwrap() {
        ts.time.unscaled_delta_time = float(&step["dt"]);
        ts.time.delta_time = float(step.get("sdt").unwrap_or(&step["dt"]));
        apply(&mut ts.tree, step);
        for o in step["ops"].as_array().unwrap() {
            op(&mut ts, &mut enabled, &mut trace, o);
        }
        ts.frame();
        post.push(record(&mut ts, &mut trace));
    }
    post
}
