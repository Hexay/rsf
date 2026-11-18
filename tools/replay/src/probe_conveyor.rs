//! Vanilla's conveyor multi-frame stops, from its `probe.jsonl` (`IndustrialConveyor.RunConveyor`
//! watching `multiFrame*`): strict mode stops a run on wall time, and the next run's entry shows
//! where (rsf_server::io::industrial::conveyor_frames).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::probes::Rec;

const IN_PROCESS: &str = "this.multiFrameTransferInProcess";

/// `(in process, output, input)` at a run's entry; `None` unwatched.
fn frame(r: &Rec) -> Option<(bool, i64, i64)> {
    let get = |k: &str| r.v.get(k);
    Some((get(IN_PROCESS)?.as_bool()?, get("this.multiFrameOutputIndex")?.as_i64()?, get("this.multiFrameInputIndex")?.as_i64()?))
}

/// `{net id: [[run, output, input], …]}`: each run (1-based, from `origin`, the pins' clock
/// start) after which the next one entered in process with new indices.
pub fn stops(recs: &[Rec], origin: f64) -> BTreeMap<String, Vec<[u32; 3]>> {
    let mut by_ent: BTreeMap<u64, Vec<&Rec>> = BTreeMap::new();
    for r in recs.iter().filter(|r| r.f == "IndustrialConveyor.RunConveyor" && r.t >= origin) {
        if let Some(e) = r.ent {
            by_ent.entry(e).or_default().push(r);
        }
    }
    let mut out = BTreeMap::new();
    for (e, mut runs) in by_ent {
        runs.sort_by(|a, b| a.t.total_cmp(&b.t));
        let mut v = Vec::new();
        for (k, w) in runs.windows(2).enumerate() {
            let (Some(prev), Some(next)) = (frame(w[0]), frame(w[1])) else { continue };
            if next.0 && next != prev {
                v.push([k as u32 + 1, next.1 as u32, next.2 as u32]);
            }
        }
        if !v.is_empty() {
            out.insert(e.to_string(), v);
        }
    }
    out
}

/// Whether the records watch the multi-frame fields.
pub fn probed(recs: &[Rec]) -> bool {
    recs.iter().any(|r| r.f == "IndustrialConveyor.RunConveyor" && r.v.get(IN_PROCESS).is_some_and(Value::is_boolean))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(line: &str) -> Result<Rec, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    #[test]
    fn a_stop_is_the_run_before_an_in_process_entry() -> Result<(), String> {
        let v = |p: bool, o: i32, i: i32| format!(r#"{{"this.multiFrameTransferInProcess":{p},"this.multiFrameOutputIndex":{o},"this.multiFrameInputIndex":{i}}}"#);
        let recs = [
            rec(&format!(r#"{{"t":101.0,"seq":1,"fn":"IndustrialConveyor.RunConveyor","ent":9,"v":{}}}"#, v(false, 0, 0)))?,
            rec(&format!(r#"{{"t":106.0,"seq":2,"fn":"IndustrialConveyor.RunConveyor","ent":9,"v":{}}}"#, v(true, 0, 3)))?,
            rec(&format!(r#"{{"t":111.0,"seq":3,"fn":"IndustrialConveyor.RunConveyor","ent":9,"v":{}}}"#, v(false, 0, 3)))?,
        ];
        assert!(probed(&recs));
        assert_eq!(stops(&recs, 100.0)["9"], vec![[1, 0, 3]]);
        assert!(stops(&recs, 102.0).is_empty(), "the stopped run is before the clock");
        Ok(())
    }
}
