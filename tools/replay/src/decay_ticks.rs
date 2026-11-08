//! Decay clock ticks from vanilla's probe records (`probe.jsonl` beside the capture), for runs
//! ClockTap does not hook; each lands on vanilla's clock through the latest recorded frame:
//! - `entity_decay`: `DecayEntity.OnDecay` — its `decayDeltaTime` (`dt`) and, when the probe
//!   watches it, `this.decayVariance` (`var`);
//! - `vehicle_decay`: `BaseEntity.IsOutside()` (the overload without a position) on a modular
//!   car, a siege weapon or a balloon, which only their `DecayTick` calls once its gate passed; `ret` → `flags`;
//! - `demolish_stop` / `rotate_stop`: `DecayEntity.StopBeingDemolishable` /
//!   `BuildingBlock.StopBeingRotatable`.
//!
//! Consumed by rsf_server::clocks (restored entities only).

use std::path::Path;

use serde_json::Value;

use crate::clock_ticks::{Rec, frames, time_at};
use crate::probes::Rec as Probe;

const SITES: [(&str, &str); 4] = [
    ("DecayEntity.OnDecay", "entity_decay"),
    ("BaseEntity.IsOutside", "vehicle_decay"),
    ("DecayEntity.StopBeingDemolishable", "demolish_stop"),
    ("BuildingBlock.StopBeingRotatable", "rotate_stop"),
];

fn bits(v: Option<&Value>) -> Option<u32> {
    u32::from_str_radix(v?.as_str()?.strip_prefix("0x")?, 16).ok()
}

/// The derived records of one probe call, `None` when it is not one of the sites'.
fn record(p: &Probe, tt: f32) -> Option<Rec> {
    let (_, kind) = SITES.iter().find(|(f, _)| *f == p.f)?;
    let mut r = Rec { t: p.t, tt: Some(tt.to_bits()), clock: (*kind).into(), ent: Some(p.ent?), ..Default::default() };
    match *kind {
        "entity_decay" => {
            r.dt = Some(bits(p.v.get("decayDeltaTime"))?);
            r.var = bits(p.v.get("this.decayVariance"));
        }
        "vehicle_decay" => {
            if p.v.contains_key("position") {
                return None;
            }
            r.flags = vec![u8::from(p.v.get("ret")?.as_bool()?)];
        }
        _ => {}
    }
    Some(r)
}

/// The derived records, none for a kind `clocks` already has or without vanilla's frame times.
pub fn derive(capture: &str, clocks: &[Rec], at: impl Fn(f64) -> f64) -> Vec<Rec> {
    let frames = frames(clocks);
    let path = Path::new(capture).with_file_name("probe.jsonl");
    let (false, Ok(text)) = (frames.is_empty(), std::fs::read_to_string(path)) else {
        return Vec::new();
    };
    let needles: Vec<(String, &str)> = SITES
        .iter()
        .filter(|(_, k)| !clocks.iter().any(|r| r.clock == *k))
        .map(|(f, k)| (format!("\"fn\":\"{f}\""), *k))
        .collect();
    let mut out = Vec::new();
    for line in text.lines().filter(|l| needles.iter().any(|(n, _)| l.contains(n.as_str()))) {
        let Ok(mut p) = serde_json::from_str::<Probe>(line) else { continue };
        p.t = at(p.t);
        if let Some(r) = time_at(&frames, p.t).and_then(|tt| record(&p, tt)) {
            out.push(r);
        }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    tracing::info!("{} decay ticks from probe records", out.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(line: &str) -> Result<Probe, String> {
        serde_json::from_str(line).map_err(|e| e.to_string())
    }

    #[test]
    fn probe_calls_become_clock_records() -> Result<(), String> {
        let on_decay = probe(r#"{"t":5.0,"seq":1,"fn":"DecayEntity.OnDecay","ent":9,"v":{"decayDeltaTime":"0x4416000b","this.decayVariance":"0x3f75c28f"}}"#)?;
        let r = record(&on_decay, 2.0).ok_or("no decay tick")?;
        assert_eq!((r.clock.as_str(), r.ent, r.dt, r.var, r.tt), ("entity_decay", Some(9), Some(0x4416_000b), Some(0x3f75_c28f), Some(2f32.to_bits())));
        let outside = probe(r#"{"t":5.0,"seq":2,"fn":"BaseEntity.IsOutside","ent":7,"v":{"ret":false}}"#)?;
        assert_eq!(record(&outside, 2.0).map(|r| r.flags), Some(vec![0]));
        let inner = probe(r#"{"t":5.0,"seq":3,"fn":"BaseEntity.IsOutside","depth":1,"ent":7,"v":{"position":["0x0","0x0","0x0"],"ret":true}}"#)?;
        assert!(record(&inner, 2.0).is_none(), "the position overload is not DecayTick's call");
        let stop = probe(r#"{"t":5.0,"seq":4,"fn":"DecayEntity.StopBeingDemolishable","ent":3,"v":{}}"#)?;
        assert_eq!(record(&stop, 2.0).map(|r| r.clock), Some("demolish_stop".to_owned()));
        Ok(())
    }
}
