//! A saved node's local position for the oracle's Transform stub: ours builds a node from its `save`, the
//! oracle from its fields, so without `transform.*` keys vanilla saw (0,0,0) (HasMovedInLS's oldPosLS).
//! TODO(exact): rotation too (`baseEntity.rot` is Euler degrees; Quaternion.Euler isn't routed here).

use std::sync::OnceLock;

use rsf_vectors::Node;
use rsf_vectors::proto::{Schema, Val};
use serde_json::Value;

use crate::graph::Graph;
use crate::mono::P;

fn schema() -> Option<&'static Schema> {
    static S: OnceLock<Option<Schema>> = OnceLock::new();
    S.get_or_init(|| Schema::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(rsf_vectors::proto::DEFAULT_SCHEMA)).ok())
        .as_ref()
}

/// Sets `transform.localPosition` from `n`'s save when `n` records no position. Err: why it couldn't.
pub fn prime(g: &mut Graph, o: P, n: &Node) -> Result<(), String> {
    let Some(save) = &n.save else { return Ok(()) };
    if n.v.keys().any(|k| k == "transform.position" || k == "transform.localPosition") {
        return Ok(());
    }
    let leaves = rsf_vectors::save::decode(schema().ok_or("no proto schema")?, save)?;
    let axis = |a: &str| match leaves.get(&format!("baseEntity.pos.{a}")) {
        Some(Val::F32(b)) => *b,
        _ => 0,
    };
    let pos = Value::from(["x", "y", "z"].map(|a| format!("0x{:08x}", axis(a))).to_vec());
    if std::env::var_os("RSF_ORACLE_TRACE").is_some() {
        eprintln!("pose {}#{:?}: {pos} of {:?}", n.ty, n.id, leaves.keys().filter(|k| k.starts_with("baseEntity")).collect::<Vec<_>>());
    }
    g.set(o, "transform.localPosition", &pos)
}
