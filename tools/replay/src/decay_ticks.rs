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

use std::collections::HashSet;
use std::io::{BufRead, BufReader};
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
fn record(p: &Probe, tt: Option<f32>) -> Option<Rec> {
    let (_, kind) = SITES.iter().find(|(f, _)| *f == p.f)?;
    let mut r = Rec { t: p.t, tt: tt.map(f32::to_bits), clock: (*kind).into(), ent: Some(p.ent?), ..Default::default() };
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

/// The frames that ran a client's `decay.forcedecaytick`: the replay sends that command, so its `OnDecay` calls are
/// no clock ticks. ClockTap stamps few frames: the client's own packets stamp the command's.
#[derive(Default)]
struct Forced {
    stamps: Vec<(f64, f32)>,
    frames: HashSet<u32>,
}

impl Forced {
    fn read(capture: &str, frames: &[(f64, f32)], at: impl Fn(f64) -> f64) -> Self {
        let Ok(f) = std::fs::File::open(capture) else { return Self::default() };
        let mut out = Self { stamps: frames.to_vec(), frames: HashSet::new() };
        for line in BufReader::new(f).lines().map_while(Result::ok).filter(|l| l.contains("\"dir\":\"in\"")) {
            let Ok(p) = serde_json::from_str::<ClientPacket>(&line) else { continue };
            let Some(tt) = p.tt else { continue };
            out.stamps.push((at(p.t), f32::from_bits(tt)));
            if p.kind == "ConsoleCommand" && forces_decay(&p.raw) {
                out.frames.insert(tt);
            }
        }
        out
    }

    fn ran(&self, t: f64) -> bool {
        !self.frames.is_empty() && time_at(&self.stamps, t).is_some_and(|tt| self.frames.contains(&tt.to_bits()))
    }
}

#[derive(serde::Deserialize)]
struct ClientPacket {
    t: f64,
    #[serde(rename = "type")]
    kind: String,
    tt: Option<u32>,
    raw: String,
}

fn forces_decay(raw: &str) -> bool {
    // the message id and the text's length come first
    let byte = |h: &[u8; 2]| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok();
    let text: Vec<u8> = raw.as_bytes().as_chunks::<2>().0.iter().skip(5).filter_map(byte).collect();
    text.split(u8::is_ascii_whitespace).next().is_some_and(|c| c.eq_ignore_ascii_case(b"decay.forcedecaytick"))
}

/// The derived records, none for a kind `clocks` already has. Without vanilla's frame times (a
/// capture before ClockTap's `tt`) only `vehicle_decay`, untimed until `anchor`.
pub fn derive(capture: &str, clocks: &[Rec], at: impl Fn(f64) -> f64) -> Vec<Rec> {
    let frames = frames(clocks);
    let path = Path::new(capture).with_file_name("probe.jsonl");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let needles: Vec<(String, &str)> = SITES
        .iter()
        .filter(|(_, k)| !clocks.iter().any(|r| r.clock == *k) && (!frames.is_empty() || *k == UNTIMED))
        .map(|(f, k)| (format!("\"fn\":\"{f}\""), *k))
        .collect();
    // ClockTap records every HorseDecay run: such a horse's IsOutside is not a second decay.
    let horses: HashSet<u64> = clocks.iter().filter(|r| r.clock == "horse_decay").filter_map(|r| r.ent).collect();
    let forced = if text.contains("\"fn\":\"DecayEntity.OnDecay\"") { Forced::read(capture, &frames, &at) } else { Forced::default() };
    let mut out = Vec::new();
    for line in text.lines().filter(|l| needles.iter().any(|(n, _)| l.contains(n.as_str()))) {
        let Ok(mut p) = serde_json::from_str::<Probe>(line) else { continue };
        p.t = at(p.t);
        let tt = if frames.is_empty() { Some(None) } else { time_at(&frames, p.t).map(Some) };
        if let Some(r) = tt.and_then(|tt| record(&p, tt))
            && !(r.clock == UNTIMED && r.ent.is_some_and(|e| horses.contains(&e)))
            && !(r.clock == "entity_decay" && forced.ran(p.t))
        {
            out.push(r);
        }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    tracing::info!("{} decay ticks from probe records", out.len());
    out
}

/// The only kind derived without frame times.
pub const UNTIMED: &str = "vehicle_decay";

/// Untimed records' `tt`: the start save's `Time.time` plus the time since the window's start
/// (`origin`, the pins' clock); Time.time's lag behind wall is not modelled. One past the end
/// save's mark (`save_at`) is dropped: on that map it could land before ours' save, but not in
/// vanilla's (clocks2-warp-s13: a run 2 s after `save-end-13`).
pub fn anchor(recs: &[Rec], start: Option<f64>, origin: f64, save_at: Option<f64>) -> std::borrow::Cow<'_, [Rec]> {
    let untimed = |r: &Rec| r.tt.is_none() && r.clock == UNTIMED;
    let Some(start) = start.filter(|_| recs.iter().any(untimed)) else {
        return std::borrow::Cow::Borrowed(recs);
    };
    let late = |r: &Rec| untimed(r) && save_at.is_some_and(|s| r.t > s);
    tracing::info!("{} untimed vehicle decays anchored, {} past the end save ({save_at:?}) dropped", recs.iter().filter(|r| untimed(r)).count(), recs.iter().filter(|r| late(r)).count());
    let timed = |mut r: Rec| {
        if untimed(&r) {
            r.tt = Some(((start + r.t - origin) as f32).to_bits());
        }
        r
    };
    std::borrow::Cow::Owned(recs.iter().filter(|r| !late(r)).cloned().map(timed).collect())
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
        let r = record(&on_decay, Some(2.0)).ok_or("no decay tick")?;
        assert_eq!((r.clock.as_str(), r.ent, r.dt, r.var, r.tt), ("entity_decay", Some(9), Some(0x4416_000b), Some(0x3f75_c28f), Some(2f32.to_bits())));
        let outside = probe(r#"{"t":5.0,"seq":2,"fn":"BaseEntity.IsOutside","ent":7,"v":{"ret":false}}"#)?;
        assert_eq!(record(&outside, Some(2.0)).map(|r| r.flags), Some(vec![0]));
        let inner = probe(r#"{"t":5.0,"seq":3,"fn":"BaseEntity.IsOutside","depth":1,"ent":7,"v":{"position":["0x0","0x0","0x0"],"ret":true}}"#)?;
        assert!(record(&inner, Some(2.0)).is_none(), "the position overload is not DecayTick's call");
        let stop = probe(r#"{"t":5.0,"seq":4,"fn":"DecayEntity.StopBeingDemolishable","ent":3,"v":{}}"#)?;
        assert_eq!(record(&stop, Some(2.0)).map(|r| r.clock), Some("demolish_stop".to_owned()));
        Ok(())
    }

    #[test]
    fn a_forced_decay_is_the_commands_not_the_clocks() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("decay-ticks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let tap = dir.join("tap.jsonl");
        let row = |command: &str, t: f32| {
            let text: String = command.bytes().map(|b| format!("{b:02x}")).collect();
            format!("{{\"t\":{t:.1},\"conn\":1,\"dir\":\"in\",\"type\":\"ConsoleCommand\",\"len\":25,\"to\":1,\"tt\":{},\"raw\":\"98{:02x}000000{text}\"}}\n", t.to_bits(), command.len())
        };
        let on_decay = |t: f32| format!("{{\"t\":{t:.1},\"seq\":1,\"fn\":\"DecayEntity.OnDecay\",\"ent\":9,\"v\":{{\"decayDeltaTime\":\"0x4416000b\"}}}}\n");
        std::fs::write(&tap, row("decay.forcedecaytick", 2.0) + &row("decay.tick 5", 3.0)).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("probe.jsonl"), on_decay(1.5) + &on_decay(2.5) + &on_decay(3.5)).map_err(|e| e.to_string())?;
        // ClockTap stamped neither command's frame
        let frame = Rec { t: 1.0, tt: Some(1f32.to_bits()), clock: "frame".into(), ..Default::default() };
        let got = derive(&tap.to_string_lossy(), &[frame], |t| t);
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        assert_eq!(got.iter().map(|r| r.t).collect::<Vec<_>>(), [1.5, 3.5]);
        Ok(())
    }

    #[test]
    fn untimed_vehicle_decay_lands_on_the_start_clock() -> Result<(), String> {
        let outside = probe(r#"{"t":105.0,"seq":2,"fn":"BaseEntity.IsOutside","ent":7,"v":{"ret":true}}"#)?;
        let r = record(&outside, None).ok_or("no decay tick")?;
        let recs = anchor(std::slice::from_ref(&r), Some(1000.0), 100.0, Some(110.0));
        assert_eq!(recs[0].tt, Some(1005f32.to_bits()));
        assert!(matches!(anchor(&recs, Some(1000.0), 100.0, None), std::borrow::Cow::Borrowed(_)), "timed records stay");
        assert!(anchor(std::slice::from_ref(&r), Some(1000.0), 100.0, Some(104.0)).is_empty(), "past the end save");
        Ok(())
    }
}
