use std::io::Write;
use std::sync::{Arc, Mutex};

use bevy_ecs::prelude::World;
use serde_json::{Value, json};

use super::*;
use crate::sim::SimTime;

#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Write for Sink {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

const TOML: &str = r#"
[[probe]]
fn = "A.Outer"
args = ["x", "absent"]
watch = ["this.aim"]
ret = true

[[probe]]
fn = "A.Inner"

[[probe]]
fn = "A.Canon"
tags = ["A.Ported"]
ret = true
auto = true
"#;

/// port: A.Ported(Single,Boolean) — the macro path.
#[port(user = Some(9))]
fn ported(deploy_pos: f32, _w: &World, flag: bool) -> f32 {
    if flag {
        return 2.0;
    }
    deploy_pos * 2.0
}

/// port: A.Unit
#[port]
fn unit(x: i32, s: &str) -> &str {
    let _ = x;
    s
}

fn world(sink: &Sink) -> World {
    let mut w = World::new();
    w.insert_resource(SimTime { now: std::time::Duration::from_millis(1500), ..Default::default() });
    let cfg = ProbeConfig::parse(TOML).unwrap();
    w.insert_resource(Probes::new(cfg, 1000.0, Box::new(sink.clone())));
    w
}

fn lines(sink: &Sink) -> Vec<Value> {
    let b = sink.0.lock().unwrap();
    String::from_utf8_lossy(&b).lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn site(v: Vec<(&'static str, V)>) -> impl FnOnce(&World) -> Site {
    move |_| Site { ent: Some(7), user: None, v }
}

#[test]
fn records_configured_fields_with_float_bits_and_nesting() {
    let sink = Sink::default();
    let w = world(&sink);
    let outer = call(&w, "A.Outer", site(vec![("x", 1.0f32.into()), ("y", V::Int(3)), ("this.aim", rsf_physics::v3(0.5, -0.0, 2.0).into())]));
    drop(call(&w, "A.Inner", site(vec![("k", true.into()), ("this.skip", V::Int(1))])));
    assert!(!ret(outer, false));
    let got = lines(&sink);
    assert_eq!(got.len(), 2);
    assert_eq!(got[0]["fn"], "A.Inner");
    assert_eq!((got[0]["seq"].as_u64(), got[0]["depth"].as_u64()), (Some(1), Some(1)));
    assert_eq!(got[0]["v"], json!({ "k": true }), "args omitted: undotted names only");
    assert_eq!(got[1]["t"], json!(1001.5));
    assert_eq!((got[1]["seq"].as_u64(), got[1]["depth"].as_u64(), got[1]["ent"].as_u64()), (Some(0), Some(0), Some(7)));
    assert_eq!(
        got[1]["v"],
        json!({ "x": "0x3f800000", "absent": null, "this.aim": ["0x3f000000", "0x80000000", "0x40000000"], "ret": false })
    );
}

#[test]
fn port_functions_record_by_canonical_name_only_inside_a_scope() {
    let sink = Sink::default();
    let w = world(&sink);
    assert_eq!(ported(1.5, &w, false), 3.0);
    assert!(lines(&sink).is_empty());
    {
        let _s = scope(&w);
        assert_eq!(ported(1.5, &w, false), 3.0);
        assert_eq!(ported(1.5, &w, true), 2.0);
        assert_eq!(unit(4, "s"), "s");
    }
    assert_eq!(ported(1.5, &w, false), 3.0);
    let got = lines(&sink);
    assert_eq!(got.len(), 2, "A.Unit is not configured");
    assert_eq!((got[0]["fn"].as_str(), got[0]["user"].as_u64(), got[0]["loose"].as_bool()), (Some("A.Canon"), Some(9), Some(true)));
    assert_eq!(got[0]["t"], json!(1001.5));
    assert_eq!(got[0]["v"], json!({ "deployPos": "0x3fc00000", "flag": false, "ret": "0x40400000" }));
    assert_eq!(got[1]["v"]["ret"], json!("0x40000000"), "an early return is recorded");
    let cfg = ProbeConfig::parse(TOML).unwrap();
    assert_eq!(cfg.instrumented(), ["A.Canon", "A.Inner", "A.Outer"]);
}

#[test]
fn the_checked_in_configs_parse_and_auto_probes_alias_their_tags() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    ProbeConfig::load(&dir.join("probes.toml")).unwrap();
    let auto = ProbeConfig::load(&dir.join("probes.auto.toml")).unwrap();
    assert_eq!(auto.0["Rust.DamageTypeList.Total"].f, "Rust.DamageTypeList.Total");
    let probed = auto.instrumented();
    assert!(probed.iter().any(|f| f == "DecayEntity.CanDemolish"), "a #[port] function");
    assert!(probed.iter().any(|f| f == "Planner.HasLineOfSight"), "a hand-written probe");
    assert!(!probed.iter().any(|f| f == "BaseOven.StartCooking"), "auto, without #[port]");
}

#[test]
fn an_unconfigured_function_never_builds_its_site() {
    let sink = Sink::default();
    let w = world(&sink);
    assert!(call(&w, "A.Other", |_| unreachable!()).is_none());
    assert!(call(&World::new(), "A.Outer", |_| unreachable!()).is_none());
    assert!(lines(&sink).is_empty());
}
