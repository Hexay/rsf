//! Each fireball's `InvokeRepeating(Think)` grid from vanilla's `probe.jsonl` (`FireBall.Think`,
//! `ent` = the fireball): its first `Think` in the window on the pins' clock, as `think` of the
//! `saved_fireballs`, `fireballs` and `fireball_spreads` pins (rsf_server::weapons::fireball).
//! Exact where the wire only shows the heat hits on what a viewer saw (`fire_saved`, `fire`).

use std::collections::HashMap;

use serde_json::Value;

use crate::probes::Rec;

const THINK: &str = "FireBall.Think";
const DAMAGE: &str = "FireBall.DoRadialDamage";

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

/// What `Think`'s `IsStationary` decided, read off whether `DoRadialDamage` ran under it.
#[derive(Debug, Default)]
pub struct Rests {
    /// uid → midway between the last `Think` that found it moving and the first that found it
    /// stationary, when no capped second lies between (probe-clock seconds): ours, spawned a
    /// frame or two off vanilla's `ServerInit`, still rests from that first one.
    pub first: HashMap<u64, f64>,
    /// uid → the pins'-clock times of each later `Think` that did not: vanilla's PhysX nudged it,
    /// e.g. a dropped item hitting it.
    pub unrest: HashMap<u64, Vec<f64>>,
}

/// `Rests` of every fireball; Thinks in a second where `Think` or `DoRadialDamage` was capped tell
/// nothing and are skipped.
pub fn rests(recs: &[Rec], origin: f64) -> Rests {
    let caps: Vec<(f64, f64)> =
        recs.iter().filter(|r| r.capped && (r.f == DAMAGE || r.f == THINK)).map(|r| (r.t, r.cap_end)).collect();
    let capped = |a: f64, b: f64| caps.iter().any(|&(c, e)| c < b && a < e);
    let damaged: std::collections::HashSet<(u64, u64)> =
        recs.iter().filter(|r| !r.capped && r.f == DAMAGE).filter_map(|r| Some((r.ent?, r.seq))).collect();
    let mut thinks: Vec<&Rec> = recs.iter().filter(|r| !r.capped && r.f == THINK && r.ent.is_some()).collect();
    thinks.sort_by_key(|r| r.seq);
    let mut out = Rests::default();
    let mut last: HashMap<u64, f64> = HashMap::new();
    for r in thinks {
        let Some(uid) = r.ent else { continue };
        let prev = last.insert(uid, r.t);
        if damaged.contains(&(uid, r.seq + 1)) {
            if let Some(p) = prev.filter(|&p| !out.first.contains_key(&uid) && !capped(p, r.t)) {
                out.first.insert(uid, (p + r.t) / 2.0);
            }
            out.first.entry(uid).or_insert(f64::NAN);
        } else if out.first.contains_key(&uid) && r.t >= origin && !capped(r.t, r.t) {
            out.unrest.entry(uid).or_default().push(r.t - origin);
        }
    }
    out.first.retain(|_, t| !t.is_nan());
    out
}

/// Sets `think` on every fireball pin (by `uid`) whose fireball `Think`s in the probes, its
/// `rest_after` from its first stationary `Think` (the wire's snapshots only bound it), and
/// `fireball_unrest`.
pub fn pin(pins: &mut Value, recs: &[Rec], origin: f64) {
    let r = rests(recs, origin);
    let unrest: HashMap<String, Vec<f64>> = r.unrest.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    pins["fireball_unrest"] = serde_json::json!(unrest);
    let inits: HashMap<u64, f64> =
        recs.iter().filter(|r| !r.capped && r.f == "FireBall.ServerInit").filter_map(|r| Some((r.ent?, r.t))).collect();
    let thinks = first_thinks(recs, origin);
    for k in ["saved_fireballs", "fireballs", "fireball_spreads"] {
        for p in pins[k].as_array_mut().into_iter().flatten() {
            let Some(uid) = p["uid"].as_u64() else { continue };
            if let Some(&t) = thinks.get(&uid) {
                p["think"] = Value::from(t);
            }
            if let (Some(rest), Some(init)) = (r.first.get(&uid), inits.get(&uid))
                && !p["rest"].is_null()
            {
                p["rest_after"] = Value::from(rest - init);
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

    #[test]
    fn unrest_is_a_think_without_damage_after_rest() -> Result<(), String> {
        let recs = [
            rec(r#"{"t":100.1,"seq":1,"fn":"FireBall.Think","ent":7}"#)?,
            rec(r#"{"t":100.6,"seq":2,"fn":"FireBall.Think","ent":7}"#)?,
            rec(r#"{"t":100.6,"seq":3,"fn":"FireBall.DoRadialDamage","ent":7}"#)?,
            rec(r#"{"t":101.1,"seq":4,"fn":"FireBall.Think","ent":7}"#)?,
            rec(r#"{"t":102.0,"seq":5,"fn":"FireBall.DoRadialDamage","capped":true}"#)?,
            rec(r#"{"t":102.1,"seq":6,"fn":"FireBall.Think","ent":7}"#)?,
        ];
        let r = rests(&recs, 100.0);
        let u = &r.unrest;
        assert_eq!(u.len(), 1);
        assert!(u[&7].len() == 1 && (u[&7][0] - 1.1).abs() < 1e-9, "before rest and capped seconds skipped: {u:?}");
        assert!((r.first[&7] - 100.35).abs() < 1e-9);
        Ok(())
    }
}
