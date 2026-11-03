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
"#;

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
fn an_unconfigured_function_never_builds_its_site() {
    let sink = Sink::default();
    let w = world(&sink);
    assert!(call(&w, "A.Other", |_| unreachable!()).is_none());
    assert!(call(&World::new(), "A.Outer", |_| unreachable!()).is_none());
    assert!(lines(&sink).is_empty());
}
