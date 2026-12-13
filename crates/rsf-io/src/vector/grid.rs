//! `Powergrid.enabled && PowergridManager.ServerInstance != null` in a vector: what it recorded, a refusal when
//! ours reads it unrecorded (`Convars::powergrid`), and one when vanilla reads it and ours doesn't.

use std::cell::Cell;

use rsf_vectors::format::Node;
use rsf_vectors::{Vector, reason};
use serde_json::{Map, Value};

const ENABLED: &str = "Powergrid.enabled";
const MANAGER: &str = "PowergridManager.ServerInstance.isSpawned";

thread_local!(static READ: Cell<bool> = const { Cell::new(false) });

/// `Convars::powergrid` reports each read here.
pub(crate) fn note_read() {
    READ.set(true);
}

pub(crate) fn unrecorded() -> String {
    reason::unrecorded(ENABLED)
}

/// `None`: the record doesn't settle it.
pub(super) fn recorded(s: &Map<String, Value>) -> Option<bool> {
    let (on, manager) = (s.get(ENABLED).and_then(Value::as_bool), s.get(MANAGER).map(|v| !v.is_null()));
    if on == Some(false) || manager == Some(false) { Some(false) } else { on.zip(manager).map(|(a, b)| a && b) }
}

pub(super) fn start() {
    READ.set(false);
}

/// After the call on a vector that doesn't record it.
pub(super) fn verify(v: &Vector) -> Result<(), String> {
    let vanilla = std::iter::once((v.f.as_str(), v.ent)).chain(v.calls.iter().map(|c| (c.f.as_str(), c.ent))).find(|(f, e)| reads(v, f, *e));
    match vanilla {
        Some((f, _)) if !READ.get() => Err(reason::detail(unrecorded(), format!("vanilla reads it in {f}, ours doesn't"))),
        _ => Ok(()),
    }
}

/// Whether vanilla's `f` on `ent` gets to its read: the methods `rsre xref reads` lists for the IO classes, the
/// ElectricGenerator ones that call them, and the test each puts before the read.
fn reads(v: &Vector, f: &str, ent: Option<u64>) -> bool {
    let node = || ent.and_then(|e| v.pre.nodes.iter().find(|n| n.id == Some(e)));
    let Some((ty, m)) = f.rsplit_once('.') else { return false };
    match (ty, m) {
        ("ElectricGenerator", "GetCurrentEnergy" | "GetHasPower" | "CalculateCurrentEnergy" | "GetPassthroughAmount" | "UpdateOutputs") => {
            node().and_then(|n| num(n, "requiredPowergridStage")).is_none_or(|x| x > 0)
        }
        ("PowergridIOAccessPoint", "GetHasPower" | "AllowWireConnections") => true,
        // behind Flags.Reserved4
        ("WaterCatcher", "RequiresPowergridToProduce" | "Server_OnPowergridStageChanged") => {
            node().and_then(|n| num(n, "flags")).is_none_or(|x| x & i64::from(crate::graph::RESERVED4) != 0)
        }
        _ => false,
    }
}

fn num(n: &Node, k: &str) -> Option<i64> {
    n.v.get(k).and_then(Value::as_i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statics(s: &str) -> Map<String, Value> {
        serde_json::from_str(s).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn half_a_record_settles_it_only_when_off() {
        let r = |s| recorded(&statics(s));
        assert_eq!(r(r#"{"Powergrid.enabled":true,"PowergridManager.ServerInstance.isSpawned":true}"#), Some(true));
        assert_eq!(r(r#"{"Powergrid.enabled":true,"PowergridManager.ServerInstance.isSpawned":null}"#), Some(false));
        assert_eq!(r(r#"{"Powergrid.enabled":false}"#), Some(false));
        assert_eq!(r(r#"{"Powergrid.enabled":true}"#), None);
        assert_eq!(r("{}"), None);
    }

    #[test]
    fn vanillas_read_without_ours_is_refused() {
        let generator = |stage: i64| {
            serde_json::from_value::<Vector>(serde_json::json!({
                "fn": "IOEntity.MarkDirty", "ent": 1, "src": "a#1",
                "calls": [{ "fn": "ElectricGenerator.GetPassthroughAmount", "ent": 2 }],
                "pre": { "nodes": [{ "id": 2, "type": "ElectricGenerator", "v": { "requiredPowergridStage": stage } }] }, "post": {},
            }))
            .unwrap_or_else(|e| panic!("{e}"))
        };
        start();
        assert!(verify(&generator(0)).is_ok(), "no stage needed: vanilla stops before the read");
        assert!(verify(&generator(2)).is_err_and(|w| w.starts_with("unrecorded: Powergrid.enabled")));
        note_read();
        assert!(verify(&generator(2)).is_ok());
    }
}
