//! firstdiv's `wire` stream: per connection, the server→client messages in send order, vanilla's
//! `tap.jsonl` (window slice) or A's `ours.jsonl` against B's `ours.jsonl`. A connection parts at the
//! first message whose type differs (order) or whose send time, relative to the first message's
//! offset, moves by more than `--wire-tol` seconds (timing). See docs/net/replay/STREAMS.md § First divergence.

use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::Path;

use serde::Deserialize;

use crate::firstdiv::{Ctx, Mode};
use crate::spawndiff::first::First;

#[derive(Deserialize)]
struct Line {
    t: f64,
    conn: u64,
    dir: String,
    #[serde(rename = "type")]
    ty: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Msg {
    pub t: f64,
    pub ty: String,
}

/// S2C messages per connection with `t` in `[from, to]`, times relative to `origin`.
/// `clock` puts a raw tap's wall stamps on the window's warped clock (crate::warp); identity for ours.
fn sends(p: &Path, (origin, from, to): (f64, f64, f64), clock: &dyn Fn(f64) -> f64) -> Result<BTreeMap<u64, Vec<Msg>>, String> {
    let f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut out: BTreeMap<u64, Vec<Msg>> = BTreeMap::new();
    for line in std::io::BufReader::new(f).lines() {
        let line = line.map_err(|e| format!("{}: {e}", p.display()))?;
        let Ok(l) = serde_json::from_str::<Line>(&line) else { continue };
        let t = clock(l.t);
        if l.dir == "out" && t >= from && t <= to {
            out.entry(l.conn).or_default().push(Msg { t: t - origin, ty: l.ty });
        }
    }
    Ok(out)
}

/// Where one connection's sends part: (index, what, whether it's timing).
pub fn part(a: &[Msg], b: &[Msg], tol: f64) -> Option<(usize, String)> {
    let dt0 = b.first()?.t - a.first()?.t;
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x.ty != y.ty {
            return Some((i, format!("order: #{i} {} / {}", x.ty, y.ty)));
        }
        let d = (y.t - x.t) - dt0;
        if d.abs() > tol {
            return Some((i, format!("timing: #{i} {} moved {:+.3}s (offset {:+.3}s from #0)", x.ty, d, dt0)));
        }
    }
    (a.len() != b.len()).then(|| {
        let i = a.len().min(b.len());
        let (side, m) = if a.len() > b.len() { ("only vanilla/A", &a[i]) } else { ("only ours/B", &b[i]) };
        (i, format!("count: {} / {} sends, #{i} {} {side}", a.len(), b.len(), m.ty))
    })
}

fn context(a: &[Msg], b: &[Msg], i: usize) -> Vec<String> {
    let cell = |s: &[Msg], k: usize| s.get(k).map_or("-".to_owned(), |m| format!("{:.3} {}", m.t, m.ty));
    (i.saturating_sub(2)..i + 3).map(|k| format!("#{k}: {} | {}", cell(a, k), cell(b, k))).collect()
}

/// The `wire` stream (`firstdiv::STREAMS`).
pub fn stream(c: &Ctx) -> Result<Result<Vec<First>, String>, String> {
    let ours = c.b.join("ours.jsonl");
    let (a_file, pairs, a_span, b_origin) = match c.mode {
        Mode::Det => return Ok(Err("det: no per-connection capture".into())),
        Mode::Window => {
            let report = c.b.join("report.json");
            if !c.a.join("tap.jsonl").exists() || !ours.exists() || !report.exists() {
                return Ok(Err("needs tap.jsonl / ours.jsonl + report.json".into()));
            }
            let r: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&report).map_err(|e| format!("{}: {e}", report.display()))?)
                .map_err(|e| format!("{}: {e}", report.display()))?;
            let w = &r["window"];
            let (Some(start), Some(end), Some(oo)) = (w["start"].as_f64(), w["end"].as_f64(), w["ours_origin"].as_f64()) else {
                return Ok(Err("report.json has no window".into()));
            };
            let pairs: Vec<(u64, u64)> = r["connections"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| Some((x["conn"].as_u64()?, x["ours_conn"].as_u64()?)))
                .collect();
            (c.a.join("tap.jsonl"), Some(pairs), (start, start, end), oo)
        }
        Mode::Ab => {
            if !c.a.join("ours.jsonl").exists() || !ours.exists() {
                return Ok(Err("needs both runs' ours.jsonl".into()));
            }
            (c.a.join("ours.jsonl"), None, (0.0, f64::MIN, f64::MAX), 0.0)
        }
    };
    let warp = if matches!(c.mode, Mode::Window) { crate::warp::Warp::of_capture(&a_file)? } else { crate::warp::Warp::default() };
    let (va, vb) = (sends(&a_file, a_span, &|t| warp.at(t))?, sends(&ours, (b_origin, f64::MIN, f64::MAX), &|t| t)?);
    let pairs = pairs.unwrap_or_else(|| va.keys().filter(|k| vb.contains_key(k)).map(|&k| (k, k)).collect());
    let frames = crate::randdiff::load(&c.b.join("randlog.jsonl")).ok();
    let frame_at = |t: f64| {
        frames.as_ref().map_or(0, |l| l.recs[..l.recs.partition_point(|x| x.t <= t + b_origin)].last().and_then(|x| x.frame).unwrap_or(0) as i64)
    };
    let mut found = Vec::new();
    for (ca, cb) in pairs {
        let (a, b) = (va.get(&ca).map_or(&[][..], Vec::as_slice), vb.get(&cb).map_or(&[][..], Vec::as_slice));
        let Some((i, what)) = part(a, b, c.wire_tol) else { continue };
        let t = b.get(i).or(b.last()).map_or(0.0, |m| m.t);
        found.push(First { stream: "wire", frame: frame_at(t), what: format!("conn {ca}→{cb} {what}"), context: context(a, b, i) });
    }
    Ok(Ok(found))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msgs(v: &[(f64, &str)]) -> Vec<Msg> {
        v.iter().map(|&(t, ty)| Msg { t, ty: ty.into() }).collect()
    }

    #[test]
    fn parts_on_order_then_timing_against_the_first_offset_then_count() {
        let a = msgs(&[(1.0, "Entities"), (1.1, "RPCMessage"), (1.2, "Effect")]);
        assert_eq!(part(&a, &msgs(&[(1.07, "Entities"), (1.17, "RPCMessage"), (1.27, "Effect")]), 0.02), None);
        let what = |b: &[Msg]| part(&a, b, 0.02).map(|(i, w)| format!("{i} {w}"));
        assert!(what(&msgs(&[(1.0, "Entities"), (1.1, "Effect")])).is_some_and(|w| w.starts_with("1 order: #1 RPCMessage / Effect")));
        assert_eq!(
            what(&msgs(&[(1.07, "Entities"), (1.2, "RPCMessage"), (1.27, "Effect")])).as_deref(),
            Some("1 timing: #1 RPCMessage moved +0.030s (offset +0.070s from #0)")
        );
        assert_eq!(what(&a[..2]).as_deref(), Some("2 count: 3 / 2 sends, #2 Effect only vanilla/A"));
    }
}
