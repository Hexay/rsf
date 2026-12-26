use bevy_ecs::prelude::{Entity, World};
use serde_json::{Value, json};

use super::probe::{Sink, lines};
use rsf_server::probe::trace::{Trace, arm};
use rsf_server::probe::*;
use crate::sim::SimTime;

/// port: T.Leaf(Single) — traced.
#[hit]
fn leaf(dt: f32, n: i32) -> f32 {
    dt * n as f32
}

/// port: T.Mid
#[hit]
fn mid(x: f32) -> f32 {
    leaf(x, 2) + leaf(x, 3)
}

/// port: T.Top
#[hit]
fn top(x: f32) {
    mid(x);
}

fn world(probes: &str, trace: &str) -> (World, Sink, Sink) {
    let (ps, ts) = (Sink::default(), Sink::default());
    let mut w = World::new();
    w.insert_resource(SimTime { now: std::time::Duration::from_millis(1500), frame: 40, ..Default::default() });
    w.insert_resource(Probes::new(ProbeConfig::parse(probes).unwrap(), 1000.0, Box::new(ps.clone())));
    let tc = ProbeConfig::parse(trace).unwrap();
    assert_eq!(arm(&tc).len(), tc.0.len());
    w.insert_resource(Trace::new(tc, 1000.0, Box::new(ts.clone())));
    (w, ps, ts)
}

/// port: T.Hurt — traced with entities.
#[hit]
fn hurt(target: Entity, attacker: Option<Entity>, amount: f32) -> Option<Entity> {
    let _ = amount;
    attacker.or(Some(target))
}

#[test]
fn trace_records_entity_params_and_result_as_net_ids_with_ent_from_the_first() {
    let (mut w, ps, ts) = world("[[probe]]\nfn = \"T.Hurt\"\n", "[[probe]]\nfn = \"T.Hurt\"\n");
    w.insert_resource(crate::entity::NetIndex::default());
    let net = |id| crate::entity::Networkable { id: crate::entity::NetId(id), prefab_id: 1, group: None, creation_frame: 0 };
    let (a, b) = (w.spawn(net(41)).id(), w.spawn(net(42)).id());
    let gone = w.spawn_empty().id();
    {
        let _s = scope(&w);
        hurt(a, Some(b), 2.0);
        hurt(gone, None, 1.0);
    }
    assert!(lines(&ts).is_empty(), "entities wait for the step's end");
    rsf_server::probe::trace::flush(&w);
    let got = lines(&ts);
    assert_eq!(got.len(), 2);
    assert_eq!(got[0]["ent"], json!(41));
    assert_eq!(got[0]["pt"], Value::Null, "no replay pins");
    assert_eq!(got[0]["v"], json!({ "target": 41, "attacker": 42, "amount": "0x40000000", "ret": 42 }));
    assert_eq!(got[1]["v"]["target"], json!(format!("e{gone}")));
    assert!(lines(&ps).iter().all(|r| r["v"].get("target").is_none()), "probe records never carry entities");
}

#[test]
fn trace_records_an_armed_hit_fn_with_its_callers_and_leaves_the_probes_alone() {
    let (w, ps, ts) = world("", "[[probe]]\nfn = \"T.Leaf\"\nret = true\nstack = 4\nwithin = \"T.Mid\"\nwhen = { args = { n = 3 } }\n");
    {
        let _s = scope(&w);
        top(0.5);
        leaf(1.0, 3);
    }
    rsf_server::probe::trace::flush(&w);
    assert!(lines(&ps).is_empty());
    let got = lines(&ts);
    assert_eq!(got.len(), 1, "when.args keeps n = 3, within T.Mid only: {got:?}");
    assert_eq!(got[0]["fn"], "T.Leaf");
    assert_eq!(got[0]["loose"], json!(true));
    assert_eq!(got[0]["v"], json!({ "dt": "0x3f000000", "n": 3, "ret": "0x3fc00000" }));
    let stack: Vec<&str> = got[0]["stack"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(&stack[..2], ["T.Mid", "T.Top"], "innermost caller first");
}

/// port: T.Whole's first half.
#[hit]
fn half(n: i32) {
    leaf(1.0, n);
}

/// port: T.Whole(Single) — an overload.
#[hit]
fn whole_of(x: f32) {
    let _ = x;
}

/// port: T.Whole
#[hit]
fn whole(n: i32) {
    half(n);
    whole_of(1.0);
    if n > 0 {
        whole(n - 1);
    }
}

#[test]
fn a_part_inside_its_whole_is_the_same_call_and_an_overload_or_recursion_is_not() {
    let (w, _, ts) = world("", "[[probe]]\nfn = \"T.Whole\"\n[[probe]]\nfn = \"T.Leaf\"\n");
    let trace = |run: &dyn Fn()| {
        let before = lines(&ts).len();
        {
            let _s = scope(&w);
            run();
        }
        rsf_server::probe::trace::flush(&w);
        lines(&ts)[before..].iter().map(|r| format!("{}@{}", r["fn"].as_str().unwrap(), r["depth"])).collect::<Vec<_>>()
    };
    assert_eq!(trace(&|| whole(1)), ["T.Leaf@1", "T.Whole@1", "T.Leaf@2", "T.Whole@2", "T.Whole@1", "T.Whole@0"]);
    assert_eq!(trace(&|| half(0)), ["T.Leaf@1", "T.Whole@0"], "a part on its own stands for the call");
}

#[test]
fn when_filters_ent_time_frames_and_args() {
    let cfg = r#"
[[probe]]
fn = "W.Ent"
when = { ent = [7] }
[[probe]]
fn = "W.Late"
when = { t = "1002-1003" }
[[probe]]
fn = "W.Frames"
when = { frames = "30-40" }
[[probe]]
fn = "W.Arg"
when = { args = { amount = 5, "this.pos" = ["0x3f800000", "0x00000000"] } }
"#;
    let (w, ps, _) = world(cfg, "[[probe]]\nfn = \"T.Leaf\"\n");
    let site = |ent: u64, v: Vec<(&'static str, V)>| move |_: &World| Site { ent: Some(ent), user: None, v };
    let pos = || V::Floats(vec![1.0, 0.0]);
    drop(call(&w, "W.Ent", site(7, vec![])));
    drop(call(&w, "W.Ent", site(8, vec![])));
    drop(call(&w, "W.Late", site(7, vec![])));
    drop(call(&w, "W.Frames", site(7, vec![])));
    drop(call(&w, "W.Arg", site(7, vec![("amount", V::Int(5)), ("this.pos", pos())])));
    drop(call(&w, "W.Arg", site(7, vec![("amount", V::Int(4)), ("this.pos", pos())])));
    drop(call(&w, "W.Arg", site(7, vec![("amount", V::Int(5))])));
    let got: Vec<String> = lines(&ps).iter().map(|r| format!("{}:{}", r["fn"].as_str().unwrap(), r["seq"])).collect();
    assert_eq!(got, ["W.Ent:0", "W.Frames:1", "W.Arg:2"], "filtered calls take no seq");
}

#[test]
fn unexpanded_call_chains_are_refused() {
    let e = ProbeConfig::parse("[[probe]]\nfn = \"A.B\"\ncallees = 1\n").unwrap_err();
    assert!(e.contains("probes-expand"), "{e}");
}
