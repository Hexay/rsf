//! Vanilla's recorded navmesh calls (tools/tap NavTap, `RSF_TAP_NAV=1`): parsing and replaying the
//! runtime changes (tile landings, door-flag writes) in seq order, so a query sees the navmesh
//! vanilla's did (docs/server/AI.md § Oracles).

use base64::Engine;
use serde_json::{Map, Value};

use crate::NavMesh;
use crate::edit::DoorObb;

/// One `RustNavmesh.<name>` record of the default navmesh.
#[derive(Debug, Clone)]
pub struct NavRec {
    pub seq: u64,
    /// The det frame it landed in (ai-lives stamps it; None in raw captures).
    pub frame: Option<u64>,
    pub name: String,
    pub v: Map<String, Value>,
}

pub fn f(v: &Value) -> Option<f32> {
    let s = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(s, 16).ok().map(f32::from_bits)
}

pub fn v3(v: Option<&Value>) -> Option<[f32; 3]> {
    let a = v?.as_array()?;
    Some([f(a.first()?)?, f(a.get(1)?)?, f(a.get(2)?)?])
}

fn int(v: &Map<String, Value>, k: &str) -> i32 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0) as i32
}

/// A poly ref's salt (top 16 bits) counts a tile's runtime rebuilds: vanilla's differ from a freshly
/// loaded file's, the tile and poly don't.
pub const SALT: u64 = 0xFFFF << 48;

/// Vanilla's ref under our salt (a ref no salt makes valid stays as it was).
pub fn ours_ref(m: &NavMesh, r: u64) -> u64 {
    if r == 0 {
        return 0;
    }
    (1..=0xFFFFu64).map(|s| (r & !SALT) | s << 48).find(|&x| m.is_valid_poly(x)).unwrap_or(r)
}

/// The default navmesh's records of a capture (or a trimmed nav.jsonl), in seq order.
pub fn records(text: &str) -> Vec<NavRec> {
    let mut v: Vec<NavRec> = text
        .lines()
        .filter_map(|line| {
            let mut j: Value = serde_json::from_str(line).ok()?;
            let name = j.get("fn")?.as_str()?.strip_prefix("Rust.Ai.Gen2.Nav.RustNavmesh.")?.to_string();
            let Value::Object(v) = j.get_mut("v")?.take() else { return None };
            // monument navmeshes (oil rigs, labs, dungeons) are built at boot, not in the saved file
            if v.get("nav").and_then(Value::as_str).is_some_and(|n| n != "default") {
                return None;
            }
            let frame = j.get("frame").and_then(Value::as_u64);
            Some(NavRec { seq: j.get("seq").and_then(Value::as_u64).unwrap_or(0), frame, name, v })
        })
        .collect();
    v.sort_by_key(|r| r.seq);
    v
}

/// Independent navmeshes' landings (navmesh name, tile, det frame), in seq order.
pub fn independent_landings(text: &str) -> Vec<(String, [i32; 2], u64)> {
    let mut v: Vec<(u64, String, [i32; 2], u64)> = text
        .lines()
        .filter_map(|line| {
            let j: Value = serde_json::from_str(line).ok()?;
            let name = j.get("fn")?.as_str()?.strip_prefix("Rust.Ai.Gen2.Nav.RustNavmesh.")?;
            let nav = j.pointer("/v/nav")?.as_str().filter(|&n| n != "default" && matches!(name, "AddTile" | "FailTile"))?;
            let t = |k: &str| j.pointer(&format!("/v/{k}")).and_then(Value::as_i64).map(|x| x as i32);
            Some((j.get("seq")?.as_u64()?, nav.to_owned(), [t("tx")?, t("ty")?], j.get("frame")?.as_u64()?))
        })
        .collect();
    v.sort_by_key(|r| r.0);
    v.into_iter().map(|(_, n, t, f)| (n, t, f)).collect()
}

/// The default navmesh's tile landings (`AddTile`/`FailTile`) of a clocked capture, in seq order, each
/// with its frame's `Time.time`: the `clk` of the `BackgroundTileBuilder.TickOnMainThread` it ran in
/// (`RustNavigation.Tick`); a landing not directly under one is dropped.
pub fn clocked_landings(text: &str) -> Vec<(f32, NavRec)> {
    const TICK: &str = "Rust.Ai.Gen2.Nav.BackgroundTileBuilder.TickOnMainThread";
    // (seq, depth, the tick's Time.time when it is one)
    let mut calls: Vec<(u64, i64, Option<f32>)> = text
        .lines()
        .filter_map(|line| {
            let j: Value = serde_json::from_str(line).ok()?;
            let tt = (j.get("fn")?.as_str()? == TICK).then(|| j.pointer("/pre/clk/0").and_then(f)).flatten();
            Some((j.get("seq")?.as_u64()?, j.get("depth")?.as_i64()?, tt))
        })
        .collect();
    calls.sort_unstable_by_key(|c| c.0);
    records(text)
        .into_iter()
        .filter(|r| matches!(r.name.as_str(), "AddTile" | "FailTile"))
        .filter_map(|r| {
            let i = calls.partition_point(|c| c.0 < r.seq);
            (calls.get(i)?.1 == 1).then_some(())?;
            let parent = calls[..i].iter().rev().find(|c| c.1 == 0)?;
            Some((parent.2?, r))
        })
        .collect()
}

/// The records from the det start frame's `Save` on (the saved file is the navmesh then).
pub fn from_save(recs: Vec<NavRec>) -> Vec<NavRec> {
    let start = recs.iter().find(|r| r.name == "Save").map_or(0, |r| r.seq);
    recs.into_iter().filter(|r| r.seq >= start).collect()
}

pub fn is_change(name: &str) -> bool {
    matches!(name, "AddTile" | "FailTile" | "SetDoorPolyFlagsForRefs" | "SetDoorPolyFlags")
}

/// Replays a recorded navmesh change; Some(difference) when ours disagreed with the record.
pub fn apply(m: &mut NavMesh, name: &str, v: &Map<String, Value>) -> Option<String> {
    match name {
        "AddTile" => {
            let data = base64::engine::general_purpose::STANDARD.decode(v.get("data")?.as_str()?).ok()?;
            m.add_tile(int(v, "tx"), int(v, "ty"), &data);
        }
        "FailTile" => {
            m.remove_tile(int(v, "tx"), int(v, "ty"));
        }
        "SetDoorPolyFlagsForRefs" => {
            let refs: Vec<u64> = v.get("refs")?.as_array()?.iter().filter_map(Value::as_u64).map(|r| ours_ref(m, r)).collect();
            m.set_door_flags_for_refs(&refs, int(v, "state"));
        }
        "SetDoorPolyFlags" => {
            let a = v.get("axis")?.as_array()?;
            let d = DoorObb {
                center: v3(v.get("center"))?,
                half_extents: v3(v.get("halfExtents"))?,
                axis: [f(a.first()?)?, f(a.get(1)?)?],
                state: int(v, "state"),
                area: int(v, "area"),
                owner: v3(v.get("ownerPos"))?,
                owners: v.get("owners")?.as_array()?.iter().filter_map(|x| v3(Some(x))).collect(),
                max_out: int(v, "maxOutRefs").max(0) as usize,
            };
            let (_, refs) = m.set_door_flags(&d);
            let want = int(v, "outRefCount");
            if refs.len() as i32 != want.min(d.max_out as i32) {
                return Some(format!("ours changed {} polys, vanilla {want}", refs.len()));
            }
        }
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landing_takes_its_tile_tick_time_and_one_outside_a_tick_is_dropped() {
        let tick = |seq: u64, tt: &str| format!(r#"{{"seq":{seq},"fn":"Rust.Ai.Gen2.Nav.BackgroundTileBuilder.TickOnMainThread","depth":0,"v":{{}},"pre":{{"clk":["{tt}","0x0",1]}}}}"#);
        let tile = |seq: u64, name: &str, depth: i64| format!(r#"{{"seq":{seq},"fn":"Rust.Ai.Gen2.Nav.RustNavmesh.{name}","depth":{depth},"v":{{"nav":"default","tx":1,"ty":2}}}}"#);
        let other = r#"{"seq":5,"fn":"Rust.Ai.Gen2.Nav.RustNavmesh.SamplePositionPoly","depth":0,"v":{"nav":"default"}}"#;
        let text = [tick(1, "0x41000000"), tile(2, "AddTile", 1), tile(3, "FailTile", 1), tick(4, "0x41100000"), other.into(), tile(6, "AddTile", 1), tile(7, "AddTile", 0)].join("\n");
        let got: Vec<(f32, u64, String)> = clocked_landings(&text).into_iter().map(|(t, r)| (t, r.seq, r.name)).collect();
        assert_eq!(got, vec![(8.0, 2, "AddTile".into()), (8.0, 3, "FailTile".into())]);
    }
}
