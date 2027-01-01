//! Vanilla's PowergridStageChangeWorkQueue runs, from `RunList`'s records while it runs: where its
//! wall-time budget cut each frame (rsf_server::io::grid_stage_run).

use serde_json::{Value, json};

use crate::probes::Rec;

/// `(Time.time bits, currentIndex, powergridEntities.Count)` at a call's entry.
fn entry(r: &Rec) -> Option<(u32, u64, u64)> {
    let q = r.pre.as_ref()?.nodes.first()?.v.as_ref()?;
    Some((r.game_time()?.to_bits(), q.index.as_u64()?, q.grid_entities.as_u64()?))
}

/// `[{count, frames: [[Time.time bits, currentIndex after], …]}, …]`: a call's end is the next
/// one's entry, a run's last call reaches the end of the list.
fn runs(recs: &[Rec]) -> Vec<Value> {
    let calls: Vec<(u32, u64, u64)> = recs.iter().filter(|r| r.f == "PowergridStageChangeWorkQueue.RunList").filter_map(entry).collect();
    calls
        .chunk_by(|_, next| next.1 != 0)
        .filter(|run| run[0].1 == 0)
        .map(|run| {
            let count = run[0].2;
            let ends = run.iter().skip(1).map(|c| c.1).chain([count]);
            let frames: Vec<(u32, u64)> = run.iter().map(|c| c.0).zip(ends).collect();
            json!({ "count": count, "frames": frames })
        })
        .collect()
}

/// Adds the recorded runs as `pins["stage_runs"]`.
pub fn pin(pins: &mut Value, recs: &[Rec]) {
    let runs = runs(recs);
    if !runs.is_empty() {
        pins["stage_runs"] = json!(runs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(tt: u32, index: u32) -> Result<Rec, String> {
        let line = json!({"t": 1.0, "seq": 1, "fn": "PowergridStageChangeWorkQueue.RunList", "v": {"isRunning": true},
            "pre": {"nodes": [{"id": null, "v": {"currentIndex": index, "powergridEntities.Count": 34}}], "clk": [format!("{tt:#x}"), "0x0", 9]}});
        serde_json::from_value(line).map_err(|e| e.to_string())
    }

    #[test]
    fn each_frame_ends_where_the_next_begins() -> Result<(), String> {
        let recs = [rec(10, 7)?, rec(20, 0)?, rec(21, 1)?, rec(22, 5)?, rec(40, 0)?];
        let mut pins = json!({});
        pin(&mut pins, &recs);
        assert_eq!(
            pins["stage_runs"],
            json!([{"count": 34, "frames": [[20, 1], [21, 5], [22, 34]]}, {"count": 34, "frames": [[40, 34]]}]),
            "a run begun before the records is left out"
        );
        Ok(())
    }
}
