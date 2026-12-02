//! `replay groups <run dir> --passes`: each user's subscription passes, ours vs vanilla, its
//! sessions together. A pass is a frame of `GroupEnter`/`GroupLeave` sends (`sub_passes.rs`) on
//! the pins' clock: vanilla's the run's pins.json `subscription_passes_by_user` (else the tap's
//! from report.json `window.origin`, which can sit off the pins' origin: estvel-tickdt 1.68 s),
//! ours' from `ours_origin`; matched within `TOL`. Vanilla's `subs` gate reads are counted when
//! the capture has them.

use std::collections::BTreeMap;
use std::path::Path;

use capdiff::session;
use serde_json::Value;

const FRAME: f64 = 0.004;
const TOL: f64 = 0.02;

pub fn print(dir: &Path, tap: &Path, top: usize) -> Result<(), String> {
    let report: Value = read_json(&dir.join("report.json"))?;
    let w = &report["window"];
    let (origin, ours_origin, end) = (num(&w["origin"])?, num(&w["ours_origin"])?, num(&w["end"])?);
    let mut conns: BTreeMap<u64, Vec<(u64, u64)>> = BTreeMap::new();
    for c in report["connections"].as_array().ok_or("report.json: no connections")? {
        if let (Some(u), Some(v), Some(o)) = (c["userid"].as_u64(), c["conn"].as_u64(), c["ours_conn"].as_u64()) {
            conns.entry(u).or_default().push((v, o));
        }
    }
    let pinned = read_json(&dir.join("pins.json")).ok().and_then(|p| p.get("subscription_passes_by_user").cloned());
    let mut clock = crate::clock_ticks::load(&tap.display().to_string())?;
    let warp = crate::warp::Warp::new(&clock);
    clock.iter_mut().for_each(|r| r.t = warp.at(r.t));
    let tap_passes = passes(tap, origin, Some(end), &|t| warp.at(t))?;
    let ours = passes(&dir.join("ours.jsonl"), ours_origin, None, &|t| t)?;
    let subs = crate::clock_ticks::realtime::subscription_passes(&clock, origin);
    let source = if pinned.is_some() { "pins.json" } else { "tap" };
    println!("passes: vanilla {source} vs {} (pins' clock, match ±{TOL} s)", dir.display());
    for (user, cs) in conns {
        let a: Vec<f64> = match pinned.as_ref().and_then(|p| p.get(user.to_string())) {
            Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("pins.json passes: {e}"))?,
            None => merged(cs.iter().filter_map(|(v, _)| tap_passes.get(v))),
        };
        let b = merged(cs.iter().filter_map(|(_, o)| ours.get(o)));
        let gates = subs.get(&user).map_or(String::new(), |s| format!(", {} timed gates", s.len()));
        let ours_only = unmatched(&b, &a);
        let van_only = unmatched(&a, &b);
        let ids: Vec<String> = cs.iter().map(|(_, o)| o.to_string()).collect();
        println!("user {user} (ours conns {}): vanilla {}{gates}, ours {}, matched {}", ids.join(","), a.len(), b.len(), b.len() - ours_only.len());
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

/// Pass frames per connection, `clock(t) − origin`, sends up to `end` (unix) only.
fn passes(path: &Path, origin: f64, end: Option<f64>, clock: &dyn Fn(f64) -> f64) -> Result<BTreeMap<u64, Vec<f64>>, String> {
    let recs = session::load(&path.display().to_string())?;
    let mut out: BTreeMap<u64, Vec<f64>> = BTreeMap::new();
    for r in recs.iter().filter(|r| r.dir == "out" && matches!(r.ty.as_str(), "GroupEnter" | "GroupLeave")) {
        let t = clock(r.t);
        if t < origin || end.is_some_and(|e| t > e) {
            continue;
        }
        let conns = if r.conns.is_empty() { std::slice::from_ref(&r.conn) } else { r.conns.as_slice() };
        for &c in conns {
            let v = out.entry(c).or_default();
            if v.last().is_none_or(|&l| t - origin - l > FRAME) {
                v.push(t - origin);
            }
        }
    }
    Ok(out)
}

/// Several sessions' passes as one sorted list.
fn merged<'a>(lists: impl Iterator<Item = &'a Vec<f64>>) -> Vec<f64> {
    let mut v: Vec<f64> = lists.flatten().copied().collect();
    v.sort_by(f64::total_cmp);
    v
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
