//! `FlameThrower.FlameTick`'s wall-clock step from vanilla's probe records (`probe.jsonl` beside the
//! capture): `Item.LoseCondition(num)` right after `GetOwnerItem`'s `PlayerInventory.FindItemByUID`, both
//! outside any probed call. Other held entities wear their item the same way with a fixed amount, so a
//! record counts only when its amount spans the time to the tick before or after it. Becomes the clock
//! record `real_read` of rsf_server::clocks::reads `FLAME_TICK`.

use std::path::Path;

use rsf_server::clocks::reads::FLAME_TICK;

use crate::clock_ticks::{Rec, frames, time_at};
use crate::probes::Rec as Probe;

const LOSE: &str = "Item.LoseCondition";
const FIND: &str = "PlayerInventory.FindItemByUID";
/// Between the tick's clock read and its `LoseCondition` lie its two `RadiusDamage`s: some milliseconds.
const CALL_TIME: f64 = 0.02;

fn amount(p: &Probe) -> Option<f32> {
    let hex = p.v.get("amount")?.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(hex, 16).ok().map(f32::from_bits)
}

/// `(time, step)` of every flame tick among `probes`, in call order.
fn steps(probes: &[Probe]) -> Vec<(f64, f32)> {
    let worn: Vec<(f64, f32)> = probes
        .windows(2)
        .filter(|w| w[0].f == FIND && w[1].f == LOSE && w[0].depth == 0 && w[1].depth == 0)
        .filter_map(|w| Some((w[1].t, amount(&w[1])?)))
        .collect();
    let spans = |a: &(f64, f32), b: &(f64, f32)| (b.0 - a.0 - f64::from(b.1)).abs() < CALL_TIME;
    let ticked = |i: usize| worn[..i].iter().any(|a| spans(a, &worn[i])) || worn[i + 1..].iter().any(|b| spans(&worn[i], b));
    (0..worn.len()).filter(|&i| ticked(i)).map(|i| worn[i]).collect()
}

/// The flame ticks of `capture`; none without vanilla's frame times (a capture before ClockTap's `tt`).
pub fn derive(capture: &str, clocks: &[Rec], at: impl Fn(f64) -> f64) -> Vec<Rec> {
    let frames = frames(clocks);
    let Ok(text) = std::fs::read_to_string(Path::new(capture).with_file_name("probe.jsonl")) else {
        return Vec::new();
    };
    if frames.is_empty() || !text.contains(LOSE) {
        return Vec::new();
    }
    let mut probes: Vec<Probe> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    probes.sort_by_key(|p| p.seq);
    let rec = |(t, step): (f64, f32)| {
        let t = at(t);
        let tt = Some(time_at(&frames, t)?.to_bits());
        Some(Rec { t, tt, clock: "real_read".into(), user: Some(0), state: Some(FLAME_TICK.into()), rts: vec![step.to_bits()], ..Default::default() })
    };
    let out: Vec<Rec> = steps(&probes).into_iter().filter_map(rec).collect();
    tracing::info!("{} flame ticks from probe records", out.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(t: f64, seq: u64, f: &str, depth: u32, amount: f32) -> Result<Probe, String> {
        let line = format!(r#"{{"t":{t},"seq":{seq},"fn":"{f}","depth":{depth},"v":{{"amount":"0x{:08x}"}}}}"#, amount.to_bits());
        serde_json::from_str(&line).map_err(|e| e.to_string())
    }

    #[test]
    fn only_a_wear_that_spans_the_tick_before_or_after_is_a_flame_tick() -> Result<(), String> {
        let worn = [(10.0, 0, 0.3), (10.15, 0, 0.1504), (10.2, 0, 1.0), (10.3, 0, 0.1498), (10.45, 3, 0.15)];
        let mut probes = Vec::new();
        for (i, (t, depth, amount)) in worn.into_iter().enumerate() {
            let seq = 2 * i as u64;
            probes.push(call(t, seq, FIND, depth, 0.0)?);
            probes.push(call(t, seq + 1, LOSE, depth, amount)?);
        }
        assert_eq!(steps(&probes), [(10.0, 0.3), (10.15, 0.1504), (10.3, 0.1498)]);
        Ok(())
    }
}
