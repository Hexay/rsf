//! `replay groups <run dir> --passes`: each viewer's subscription passes, ours vs vanilla. A pass
//! is a frame of `GroupEnter`/`GroupLeave` sends (`sub_passes.rs`), both sides on the pins' clock
//! (report.json `window.origin` / `ours_origin`); ours' are matched to vanilla's within `TOL`.
//! Vanilla's `subs` gate reads (ClockTap, empty passes too) are counted when the capture has them.

use std::collections::BTreeMap;
use std::path::Path;

use capdiff::session;
use serde_json::Value;

const FRAME: f64 = 0.004;
const TOL: f64 = 0.02;

struct Viewer {
    user: u64,
    conn: u64,
    ours: u64,
}

pub fn print(dir: &Path, tap: &Path, top: usize) -> Result<(), String> {
    let report: Value = read_json(&dir.join("report.json"))?;
    let w = &report["window"];
    let (origin, ours_origin, end) = (num(&w["origin"])?, num(&w["ours_origin"])?, num(&w["end"])?);
    let viewers: Vec<Viewer> = report["connections"]
        .as_array()
        .ok_or("report.json: no connections")?
        .iter()
        .filter_map(|c| Some(Viewer { user: c["userid"].as_u64()?, conn: c["conn"].as_u64()?, ours: c["ours_conn"].as_u64()? }))
        .collect();
    let van = passes(tap, origin, Some(end))?;
    let ours = passes(&dir.join("ours.jsonl"), ours_origin, None)?;
    let clock = crate::clock_ticks::load(&tap.display().to_string())?;
    let subs = crate::clock_ticks::realtime::subscription_passes(&clock, origin);
    println!("passes: {} vs {} (pins' clock, match ±{TOL} s)", tap.display(), dir.display());
    for v in viewers {
        let (a, b) = (van.get(&v.conn).map_or(&[][..], Vec::as_slice), ours.get(&v.ours).map_or(&[][..], Vec::as_slice));
        let gates = subs.get(&v.user).map_or(String::new(), |s| format!(", {} timed gates", s.len()));
        let ours_only = unmatched(b, a);
        let van_only = unmatched(a, b);
        println!(
            "user {} (vanilla conn {}, ours {}): vanilla {}{gates}, ours {}, matched {}",
            v.user,
            v.conn,
            v.ours,
            a.len(),
            b.len(),
            b.len() - ours_only.len()
        );
        for (side, rows) in [("ours-only", ours_only), ("vanilla-only", van_only)] {
            if rows.is_empty() {
                continue;
            }
            let ex: Vec<String> = rows.iter().take(top).map(|(t, d)| format!("{t:.3}{d:+.3}")).collect();
            println!("  {side} {} (t, Δ to the other side's nearest): {}", rows.len(), ex.join(" "));
        }
    }
    Ok(())
}

/// Pass frames per connection, `t − origin`, sends up to `end` (unix) only.
fn passes(path: &Path, origin: f64, end: Option<f64>) -> Result<BTreeMap<u64, Vec<f64>>, String> {
    let recs = session::load(&path.display().to_string())?;
    let mut out: BTreeMap<u64, Vec<f64>> = BTreeMap::new();
    for r in recs.iter().filter(|r| r.dir == "out" && matches!(r.ty.as_str(), "GroupEnter" | "GroupLeave")) {
        if r.t < origin || end.is_some_and(|e| r.t > e) {
            continue;
        }
        let conns = if r.conns.is_empty() { std::slice::from_ref(&r.conn) } else { r.conns.as_slice() };
        for &c in conns {
            let v = out.entry(c).or_default();
            if v.last().is_none_or(|&l| r.t - origin - l > FRAME) {
                v.push(r.t - origin);
            }
        }
    }
    Ok(out)
}

/// `a`'s passes with no `b` pass within `TOL`, each with the signed gap to `b`'s nearest.
fn unmatched(a: &[f64], b: &[f64]) -> Vec<(f64, f64)> {
    a.iter()
        .filter_map(|&t| {
            let d = b.iter().map(|&u| t - u).min_by(|x, y| x.abs().total_cmp(&y.abs())).unwrap_or(f64::INFINITY);
            (d.abs() >= TOL).then_some((t, d))
        })
        .collect()
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn num(v: &Value) -> Result<f64, String> {
    v.as_f64().ok_or_else(|| format!("report.json window: not a number: {v}"))
}

#[cfg(test)]
mod tests {
    use super::unmatched;

    #[test]
    fn unmatched_passes_carry_the_gap_to_the_nearest() {
        let ours = [1.0, 2.125, 3.0];
        let van = [1.005, 2.0, 3.0];
        assert_eq!(unmatched(&ours, &van), vec![(2.125, 0.125)]);
        assert_eq!(unmatched(&van, &ours), vec![(2.0, -0.125)]);
        assert_eq!(unmatched(&[1.0], &[]).len(), 1);
    }
}
