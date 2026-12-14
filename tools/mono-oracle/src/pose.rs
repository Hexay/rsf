//! A saved node's local pose for the oracle's Transform stub: ours builds a node from its `save`, the
//! oracle from its fields, so without `transform.*` keys vanilla saw (0,0,0) (HasMovedInLS's oldPosLS).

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

fn hex(words: &[u32]) -> Value {
    Value::from(words.iter().map(|b| format!("0x{b:08x}")).collect::<Vec<_>>())
}

/// `_health` from a recorded `healthFraction` (`Health() / MaxHealth()`) when the probe took only that. Whether the
/// fraction came out right is the read-back's to say.
pub fn health(g: &mut Graph, o: P, n: &Node, fraction: &Value) -> Result<(), String> {
    let f32_of = |v: &Value| v.as_str().and_then(|s| u32::from_str_radix(s.strip_prefix("0x")?, 16).ok()).map(f32::from_bits);
    if n.v.contains_key("_health") || n.v.contains_key("health") {
        return Err("recorded beside _health".into());
    }
    let (f, max) = (f32_of(fraction), f32_of(&g.get(o, "MaxHealth()")));
    let (f, max) = f.zip(max).ok_or("no MaxHealth")?;
    let near = f * max;
    let health = [near, near.next_down(), near.next_up()].into_iter().find(|h| (h / max).to_bits() == f.to_bits()).unwrap_or(near);
    g.set(o, "_health", &Value::from(format!("0x{:08x}", health.to_bits())))
}

/// Sets `transform.localPosition` / `localRotation` from `n`'s save when `n` records neither spelling of
/// it. Err: why it couldn't.
pub fn prime(g: &mut Graph, o: P, n: &Node) -> Result<(), String> {
    let Some(save) = &n.save else { return Ok(()) };
    let has = |a: &str| n.v.contains_key(&format!("transform.{a}")) || n.v.contains_key(&format!("transform.local{}{}", a[..1].to_uppercase(), &a[1..]));
    let (pos, rot) = (!has("position"), !has("rotation"));
    if !pos && !rot {
        return Ok(());
    }
    let leaves = rsf_vectors::save::decode(schema().ok_or("no proto schema")?, save)?;
    let get = |v: &str| ["x", "y", "z"].map(|a| match leaves.get(&format!("baseEntity.{v}.{a}")) {
        Some(Val::F32(b)) => *b,
        _ => 0,
    });
    if pos {
        g.set(o, "transform.localPosition", &hex(&get("pos")))?;
    }
    if rot {
        // vanilla's Load: localRotation = Quaternion.Euler(baseEntity.rot)
        let [x, y, z] = get("rot").map(f32::from_bits);
        let q = rsf_unity::unity::euler(rsf_physics::v3(x, y, z));
        g.set(o, "transform.localRotation", &hex(&[q.x, q.y, q.z, q.w].map(f32::to_bits)))?;
    }
    Ok(())
}
