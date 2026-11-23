//! A Save override's msg (`Vector::msg` vs `Observed::msg`), leaf by leaf through the build's schema.
#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use base64::Engine as _;
use rsf_vectors::Vector;
use rsf_vectors::check::{Observed, Outcome, Port, check};
use rsf_vectors::proto::{DEFAULT_SCHEMA, Schema};
use serde_json::json;

/// `ProtoBuf.Entity { npcTargetState (198) { desiredSwimDepth (2) = 0.7 } }`.
const WROTE: [u8; 8] = [0xb2, 0x0c, 0x05, 0x15, 0x33, 0x33, 0x33, 0x3f];

struct Fixed {
    schema: Schema,
    msg: Option<Vec<u8>>,
}

impl Port for Fixed {
    fn run(&self, _: &Vector, _: &HashSet<String>) -> Option<Result<Observed, String>> {
        Some(Ok(Observed { msg: self.msg.clone(), ..Default::default() }))
    }
    fn schema(&self) -> Option<&Schema> {
        Some(&self.schema)
    }
}

fn port(msg: Option<&[u8]>) -> Fixed {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Fixed { schema: Schema::load(&root.join(DEFAULT_SCHEMA)).unwrap(), msg: msg.map(<[u8]>::to_vec) }
}

fn vector(for_disk: bool) -> Vector {
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    serde_json::from_value(json!({
        "fn": "NPCNetworking.SaveComponent", "ent": 7,
        "args": {"info": {"forDisk": for_disk, "forTransfer": false, "forConnection": null, "time": "0x3f800000", "frame": 1, "msg": b64(&[])}},
        "msg": b64(if for_disk { &[] } else { &WROTE }),
        "pre": {"nodes": []}, "post": {"nodes": []}
    }))
    .unwrap()
}

#[test]
fn a_network_save_compares_its_msg() {
    let v = vector(false);
    assert_eq!(check(&port(Some(&WROTE)), &v, &HashSet::new()), Outcome::Pass);
    let Outcome::Fail(why) = check(&port(Some(&[])), &v, &HashSet::new()) else { panic!("an unwritten msg passed") };
    assert!(why.contains("npcTargetState.desiredSwimDepth"), "{why}");
    assert!(matches!(check(&port(None), &v, &HashSet::new()), Outcome::Fail(_)), "an unreported network msg passed");
}

#[test]
fn a_disk_save_compares_a_reported_msg_only() {
    let v = vector(true);
    assert_eq!(check(&port(None), &v, &HashSet::new()), Outcome::Pass);
    assert_eq!(check(&port(Some(&[])), &v, &HashSet::new()), Outcome::Pass);
    assert!(matches!(check(&port(Some(&WROTE)), &v, &HashSet::new()), Outcome::Fail(_)), "a msg vanilla didn't write passed");
}
