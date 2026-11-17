//! `navtiles <probe.jsonl> <det.jsonl> <out.jsonl>`: a det capture's default-navmesh changes (and
//! independents' landings, no data) after its `start.navmesh` save (tools/tap `RSF_TAP_NAV=1`), each stamped with the det frame it landed
//! in, for the server's `+rsf.navtiles` (docs/server/NPCS.md § Live brains). Frames come from the
//! clocked probes (`clk` = Time.time, realtime, frameCount; det frame = frameCount − det.jsonl's
//! `start`); arm `BackgroundTileBuilder.TickOnMainThread` with `clock = true` so every landing has
//! its parent's frame.

use std::io::Write;

use serde_json::Value;

const NAV: &str = "Rust.Ai.Gen2.Nav.RustNavmesh.";

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [probe, det, out] = a.as_slice() else { return Err("usage: navtiles <probe.jsonl> <det.jsonl> <out.jsonl>".into()) };
    let read = |p: &str| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"));
    let start = read(det)?
        .lines()
        .find_map(|l| serde_json::from_str::<Value>(l).ok()?.get("start")?.as_u64())
        .ok_or("det.jsonl: no start frame")?;
    let (mut marks, mut changes, mut saved) = (Vec::new(), Vec::new(), false);
    for line in read(probe)?.lines() {
        let Ok(mut j) = serde_json::from_str::<Value>(line) else { continue };
        let seq = j.get("seq").and_then(Value::as_u64).unwrap_or(0);
        if let Some(f) = j.pointer("/pre/clk/2").and_then(Value::as_u64) {
            marks.push((seq, f.saturating_sub(start)));
        }
        let name = j.get("fn").and_then(Value::as_str).and_then(|f| f.strip_prefix(NAV)).unwrap_or("").to_owned();
        if j.pointer("/v/nav").and_then(Value::as_str) != Some("default") {
            // independents' landings, frames only: the boot timing pin (AI.md § Independent navmeshes)
            if saved && matches!(name.as_str(), "AddTile" | "FailTile") && j.pointer("/v/nav").is_some_and(Value::is_string) {
                if let Some(v) = j.get_mut("v").and_then(Value::as_object_mut) {
                    v.remove("data");
                }
                if let Some(o) = j.as_object_mut() {
                    o.remove("t");
                }
                changes.push((seq, j));
            }
            continue;
        }
        saved |= name == "Save";
        if saved && matches!(name.as_str(), "Save" | "AddTile" | "FailTile" | "SetDoorPolyFlagsForRefs" | "SetDoorPolyFlags") {
            if let Some(o) = j.as_object_mut() {
                o.remove("t");
            }
            changes.push((seq, j));
        }
    }
    marks.sort_unstable();
    changes.sort_by_key(|c| c.0);
    let mut w = std::io::BufWriter::new(std::fs::File::create(out).map_err(|e| format!("{out}: {e}"))?);
    let mut n = 0;
    for (seq, mut j) in changes {
        // a nested landing's parent (TickOnMainThread) takes its seq on entry, so the last mark
        // before the change is its own frame's
        let i = marks.partition_point(|m| m.0 < seq);
        let frame = i.checked_sub(1).map_or(0, |i| marks[i].1);
        j.as_object_mut().ok_or("record")?.insert("frame".into(), frame.into());
        writeln!(w, "{j}").map_err(|e| e.to_string())?;
        n += 1;
    }
    println!("navtiles: {n} changes, {} clocked marks, det start {start}", marks.len());
    Ok(())
}
