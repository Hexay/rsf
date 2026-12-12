//! One non-exact scenario on one master: the wide-probe recording (else queue it), ours traced up
//! to the divergence, calldiff, then stepdiff's input: vanilla's record with `pre`, or a vector
//! re-run of that fn (else queue it).

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::board::Row;
use crate::cmd::{self, s};
use crate::entries::Entry;
use crate::layout;
use crate::locate;
use crate::queue::{Finding, Status};
use crate::rerun::{Kind, Rerun};

pub struct Ctx {
    pub sha: String,
    pub replay: String,
    pub physx: String,
}

fn abs(p: &Path) -> String {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).display().to_string()
}

fn json(p: &Path) -> Result<Value, String> {
    serde_json::from_str(&std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?).map_err(|e| format!("{}: {e}", p.display()))
}

/// A finding with no call named yet: keyed by the board's first stream and its text.
fn pending(e: &Entry, row: &Row, status: Status, report: &str) -> Finding {
    let what: String = row.what.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect();
    Finding { scenario: e.name.clone(), frame: row.frame, fnn: format!("({})", row.stream), kind: "first".into(), site: what, status, stepdiff: None, report: report.into(), note: note(row, None) }
}

fn note(row: &Row, ids_only: Option<bool>) -> String {
    match (row.after_boot, ids_only) {
        (false, _) => "-".into(),
        (true, None) => "after-boot".into(),
        (true, Some(true)) => "after-boot:ids-only".into(),
        (true, Some(false)) => "after-boot:call".into(),
    }
}

/// Above any count or index a probed field carries: boot alone takes ~21k net ids.
const NET_ID_MIN: u64 = 10_000;

/// calldiff's first pick differs only in net ids (`ent` or id-valued fields): past a boot
/// divergence that's the boot's id shift, not a call difference.
pub(crate) fn ids_only(first: &Value) -> bool {
    if first["kind"] != "unequal" {
        return false;
    }
    let id = |x: &Value| x.as_u64().is_some_and(|n| n >= NET_ID_MIN);
    let pair = |a: &Value, b: &Value| match (a.as_array(), b.as_array()) {
        (Some(x), Some(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p == q || (id(p) && id(q))),
        _ => id(a) && id(b),
    };
    let (v, o) = (&first["vanilla"], &first["ours"]);
    first["fields"].as_array().is_some_and(|fs| {
        !fs.is_empty()
            && fs.iter().all(|f| match f.as_str().unwrap_or("") {
                "ent" => pair(&v["ent"], &o["ent"]),
                k => pair(&v["v"][k], &o["v"][k]),
            })
    })
}

/// Ours' det run traced with the wide probes, up to a few frames past the divergence.
fn ours(cx: &Ctx, e: &Entry, wide: &Path, at: i64, dir: &Path) -> Result<PathBuf, String> {
    let trace = dir.join("trace.jsonl");
    if trace.is_file() {
        return Ok(trace);
    }
    let frames = (at + 10).clamp(1, i64::from(e.frames));
    let server = format!("+rsf.trace {} +rsf.capture {}", abs(&wide.join("probes.toml")), abs(dir).to_owned() + "/capture.jsonl");
    let args = [s("det"), s("run"), e.store().display().to_string(), s("--out"), dir.display().to_string(), s("--frames"), frames.to_string(), s("--map"), e.map.clone(), s("--server"), server];
    let log = dir.with_file_name("ours.log");
    cmd::run(&cx.physx, &args, &[], &log)?;
    if trace.is_file() { Ok(trace) } else { Err(format!("ours' det run left no trace: {}", cmd::tail(&log, 5))) }
}

/// A boot-time divergence (a take, parent or connect send at frame ≤ 0): probes arm from the det
/// start, so calldiff can't see it. Its next step is det-phases from the first divergent boot id
/// (docs/net/replay/DET.md § Judge); no re-run.
fn boot(cx: &Ctx, e: &Entry, row: &Row) -> Result<Finding, String> {
    let run = cmd::read(&cx.replay, &["regress", "mine", &e.name])?;
    let from = row.boot.map_or(String::new(), |(_, id)| format!(" --from {id}"));
    let mut f = pending(e, row, Status::Boot, &format!("{run}/report.txt"));
    f.stepdiff = Some(format!("tools/det-phases.py {} {run}{from}", e.store().display()));
    Ok(f)
}

pub fn diagnose(cx: &Ctx, e: &Entry, row: &Row) -> Result<(Finding, Option<Rerun>), String> {
    if crate::board::boot_time(row.frame) {
        return Ok((boot(cx, e, row)?, None));
    }
    let at = row.frame;
    let wide = layout::wide(e, at);
    let work = layout::work(&cx.sha, e);
    if !Rerun::done(&wide) {
        return Ok((pending(e, row, Status::NeedsProbes, "-"), Some(Rerun { entry: e.clone(), kind: Kind::Wide, at })));
    }
    let trace = ours(cx, e, &wide, at, &work.join("ours"))?;
    let (txt, cj) = (work.join("calldiff.txt"), work.join("calldiff.json"));
    let rc = cmd::run(&cx.replay, &[s("calldiff"), wide.join("probe.jsonl").display().to_string(), trace.display().to_string(), s("--json"), cj.display().to_string()], &[], &txt)?;
    let report = txt.display().to_string();
    match rc {
        0 => return Ok((pending(e, row, Status::NoCall, &report), None)),
        1 => {}
        _ => return Err(format!("calldiff rc={rc}: {}", cmd::tail(&txt, 3))),
    }
    let first = json(&trace.with_file_name("calldiff.first.json"))?;
    let pick = json(&cj)?["first"].clone();
    let site = pick["decomp"].as_str().unwrap_or("-").to_owned();
    let fnn = first["fn"].as_str().unwrap_or("-").to_owned();
    let kind = first["kind"].as_str().unwrap_or("-").to_owned();
    let frame = first["tt"].as_f64().map_or(row.frame, |t| t as i64);
    let note = note(row, Some(ids_only(&pick)));
    let mut f = Finding { scenario: e.name.clone(), frame, fnn: fnn.clone(), kind: kind.clone(), site, status: Status::Ready, stepdiff: None, report, note };
    let step = |input: String| format!("task stepdiff -- {fnn} --input {input}");
    if kind == "extra" {
        f.status = Status::OursOnly;
        return Ok((f, None));
    }
    if let Some(i) = first["input"].as_str() {
        f.stepdiff = Some(step(i.to_owned()));
        return Ok((f, None));
    }
    let vec = layout::vector(e, &fnn, frame);
    if !Rerun::done(&vec) {
        f.status = Status::NeedsVector;
        return Ok((f, Some(Rerun { entry: e.clone(), kind: Kind::Vector(fnn), at: frame })));
    }
    let seq = first["seq"].as_u64().ok_or("calldiff.first.json: no seq")?;
    let call = locate::find(&wide.join("probe.jsonl"), &fnn, seq)?;
    match locate::seq_in(&vec.join("probe.jsonl"), &fnn, &call)? {
        Some(s) => f.stepdiff = Some(step(format!("{}#{s}", abs(&vec.join("probe.jsonl"))))),
        None => return Err(format!("{}: the vector re-run has no {fnn} record with pre for {call:?}", vec.display())),
    }
    Ok((f, None))
}
