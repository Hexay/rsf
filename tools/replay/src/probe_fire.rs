//! Each fireball's `InvokeRepeating(Think)` grid from vanilla's `probe.jsonl` (`FireBall.Think`,
//! `ent` = the fireball): its first `Think` in the window on the pins' clock, as `think` of the
//! `saved_fireballs`, `fireballs` and `fireball_spreads` pins (rsf_server::weapons::fireball).
//! Exact where the wire only shows the heat hits on what a viewer saw (`fire_saved`, `fire`).

use std::collections::HashMap;

use serde_json::Value;

use crate::probes::Rec;

const THINK: &str = "FireBall.Think";

/// uid → its first `Think` at or after `origin`, pins'-clock seconds. A `Think` hidden in a capped
/// second before the first recorded one (one period back, after its `ServerInit`) is restored.
pub fn first_thinks(recs: &[Rec], origin: f64) -> HashMap<u64, f64> {
    let caps: Vec<(f64, f64)> = recs.iter().filter(|r| r.capped && r.f == THINK).map(|r| (r.t, r.cap_end)).collect();
    let inits: HashMap<u64, f64> =
        recs.iter().filter(|r| r.f == "FireBall.ServerInit").filter_map(|r| Some((r.ent?, r.t))).collect();
    let mut by_uid: HashMap<u64, Vec<f64>> = HashMap::new();
    for r in recs.iter().filter(|r| !r.capped && r.f == THINK && r.t >= origin) {
        if let Some(e) = r.ent {
            by_uid.entry(e).or_default().push(r.t);
        }
    }
    let mut out = HashMap::new();
    for (uid, mut ts) in by_uid {
        ts.sort_by(f64::total_cmp);
        let mut first = ts[0];
        let period = ts.windows(2).map(|w| w[1] - w[0]).min_by(f64::total_cmp);
        if let Some(p) = period {
            let floor = inits.get(&uid).copied().unwrap_or(origin).max(origin);
            while first - p >= floor && caps.iter().any(|&(a, b)| a <= first - p && first - p < b) {
                first -= p;
            }
        }
        out.insert(uid, first - origin);
    }
    out
}

/// Sets `think` on every fireball pin (by `uid`) whose fireball `Think`s in the probes.
pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64) {
    let thinks = first_thinks(recs, origin);
    for k in ["saved_fireballs", "fireballs", "fireball_spreads"] {
        for p in pins[k].as_array_mut().into_iter().flatten() {
            if let Some(&t) = p["uid"].as_u64().and_then(|u| thinks.get(&u)) {
                p["think"] = Value::from(t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(line: &str) -> Result<Rec, String> {
        let mut r: Rec = serde_json::from_str(line).map_err(|e| e.to_string())?;
        r.cap_end = r.t.floor() + 1.0;
        Ok(r)
    }

    #[test]
    fn first_think_steps_back_over_a_capped_second() -> Result<(), String> {
        let recs = [
            rec(r#"{"t":100.2,"seq":1,"fn":"FireBall.ServerInit","ent":7}"#)?,
            rec(r#"{"t":101.0,"seq":2,"fn":"FireBall.Think","capped":true}"#)?,
            rec(r#"{"t":102.1,"seq":3,"fn":"FireBall.Think","ent":7}"#)?,
            rec(r#"{"t":102.6,"seq":4,"fn":"FireBall.Think","ent":7}"#)?,
            rec(r#"{"t":102.3,"seq":5,"fn":"FireBall.Think","ent":8}"#)?,
        ];
        let t = first_thinks(&recs, 100.0);
        assert!((t[&7] - 1.1).abs() < 1e-9, "101.1 and 101.6 were capped, 100.6 was not: {t:?}");
        assert!((t[&8] - 2.3).abs() < 1e-9);
        Ok(())
    }
}
