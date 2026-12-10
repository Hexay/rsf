//! The divergent call's record in a vector re-run. Det runs are bit-identical, so the call is the
//! same (fn, `this`) call at the same det frame and occurrence; only its `seq` differs (another
//! probe set). Frame = raw `f` − the run's det.jsonl `start`.

use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

/// det.jsonl's start frame beside a probe file.
pub fn start(probe: &Path) -> Option<u64> {
    let f = std::fs::File::open(probe.with_file_name("det.jsonl")).ok()?;
    BufReader::new(f).lines().map_while(Result::ok).find_map(|l| serde_json::from_str::<Value>(&l).ok()?["start"].as_u64())
}

/// (det frame, `this`, occurrence among that frame's (fn, this) records by seq) of record `seq`.
#[derive(Debug, PartialEq)]
pub struct Call {
    pub frame: i64,
    pub this: Option<u64>,
    pub nth: usize,
}

/// (raw frame, seq, this, has pre).
type Rec = (u64, u64, Option<u64>, bool);

/// `f`'s records in `probe` (lines naming it) until `keep_going(frame, seq)` says stop.
fn records(probe: &Path, f: &str, mut keep_going: impl FnMut(u64, u64) -> bool) -> Result<Vec<Rec>, String> {
    let file = std::fs::File::open(probe).map_err(|e| format!("{}: {e}", probe.display()))?;
    let needle = format!("\"fn\":\"{f}\"");
    let mut out = Vec::new();
    for line in BufReader::with_capacity(1 << 20, file).lines() {
        let line = line.map_err(|e| format!("{}: {e}", probe.display()))?;
        if !line.contains(&needle) {
            continue;
        }
        let Ok(r) = serde_json::from_str::<Value>(&line) else { continue };
        let (Some(fr), Some(seq)) = (r["f"].as_u64(), r["seq"].as_u64()) else { continue };
        if !keep_going(fr, seq) {
            break;
        }
        out.push((fr, seq, r["ent"].as_u64(), r.get("pre").is_some()));
    }
    Ok(out)
}

/// Where record `seq` of `f` sits in `probe` (calldiff's first divergence).
pub fn find(probe: &Path, f: &str, seq: u64) -> Result<Call, String> {
    let st = start(probe).ok_or(format!("{}: no det.jsonl start beside it", probe.display()))?;
    let mut at: Option<u64> = None;
    let recs = records(probe, f, |fr, s| {
        if s == seq {
            at = Some(fr);
        }
        // the file is in frame order: past the record's frame, its frame is complete
        at.is_none_or(|a| fr <= a)
    })?;
    let (fr, _, this, _) = *recs.iter().find(|r| r.1 == seq).ok_or(format!("{}: no {f} record #{seq}", probe.display()))?;
    let nth = recs.iter().filter(|r| r.0 == fr && r.2 == this && r.1 < seq).count();
    Ok(Call { frame: fr as i64 - st as i64, this, nth })
}

/// The same call's record in `probe` (a re-run), when recorded with `pre`: its seq.
pub fn seq_in(probe: &Path, f: &str, c: &Call) -> Result<Option<u64>, String> {
    let st = start(probe).ok_or(format!("{}: no det.jsonl start beside it", probe.display()))? as i64;
    let raw = (c.frame + st) as u64;
    let mut recs: Vec<(u64, u64, Option<u64>, bool)> = records(probe, f, |fr, _| fr <= raw)?.into_iter().filter(|r| r.0 == raw && r.2 == c.this).collect();
    recs.sort_by_key(|r| r.1);
    Ok(recs.get(c.nth).filter(|r| r.3).map(|r| r.1))
}
