//! Component nodes (`host` + `at`): compared by locator, post diffed against the same part.
#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use rsf_vectors::check::{Observed, Outcome, Port, check};
use rsf_vectors::Vector;
use serde_json::{Map, Value, json};

struct Fixed(Map<String, Value>);

impl Port for Fixed {
    fn run(&self, _: &Vector, _: &HashSet<String>) -> Option<Result<Observed, String>> {
        let mut obs = Observed::default();
        obs.parts.insert((7, "myAI.leftGun".into()), self.0.clone());
        Some(Ok(obs))
    }
}

fn vector() -> Vector {
    serde_json::from_value(json!({
        "fn": "HelicopterTurret.TurretThink", "ent": 7, "args": {},
        "pre": {"nodes": [
            {"id": null, "type": "HelicopterTurret", "host": 7, "at": "myAI.leftGun", "v": {"lastFireTime": "0x00000000", "left": true}},
            {"id": null, "type": "HelicopterTurret", "host": 7, "at": "myAI.rightGun", "v": {"lastFireTime": "0x00000000"}}
        ]},
        "post": {"nodes": [
            {"id": null, "type": "HelicopterTurret", "host": 7, "at": "myAI.leftGun", "v": {"lastFireTime": "0x3f800000"}}
        ]}
    }))
    .unwrap()
}

fn fields(fire: &str) -> Map<String, Value> {
    json!({"lastFireTime": fire, "left": true}).as_object().unwrap().clone()
}

#[test]
fn a_part_compares_by_its_locator() {
    let v = vector();
    assert_eq!(v.this().and_then(|n| n.part()), Some((7, "myAI.leftGun")));
    assert!(v.post.part(7, "myAI.rightGun").is_none());
    assert_eq!(check(&Fixed(fields("0x3f800000")), &v, &HashSet::new()), Outcome::Pass);
    let Outcome::Fail(why) = check(&Fixed(fields("0x00000000")), &v, &HashSet::new()) else { panic!("kept value passed") };
    assert!(why.contains("7.myAI.leftGun.lastFireTime"), "{why}");
}
