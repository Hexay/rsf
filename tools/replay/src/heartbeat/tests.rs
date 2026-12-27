use serde_json::json;

use super::*;

/// Every beat of these captures: this + whole seconds.
const BEAT: f64 = 0.4;
const DO: &str = "ServerMgr.DoHeartbeat";
const ITEMS: &str = "ItemManager.Heartbeat";

/// 100 frames a second from session second 0, whose `Time.time` is 50.
fn clocks() -> Vec<clock_ticks::Rec> {
    (0..4000).map(|k| f64::from(k) / 100.0).map(|t| clock_ticks::Rec { t: 100.0 + t, tt: Some((50.0 + t as f32).to_bits()), clock: "needs".into(), ..Default::default() }).collect()
}

fn pinned(lines: &[Rec]) -> (Phase, Option<f64>) {
    let clocks = clocks();
    let mut ct = clock_ticks::clock_ticks(&[], 0.0);
    pin(&mut ct, Some(lines), &clocks, 100.0, Some(50.0));
    (phase(lines, &clocks, 100.0, Some(50.0)), ct.extra("heartbeat").and_then(serde_json::Value::as_f64))
}

/// How far `at` is from [`BEAT`]; nothing pinned is infinitely far.
fn off(at: Option<f64>) -> f64 {
    at.map_or(f64::INFINITY, |at| (at - BEAT + 0.5).rem_euclid(1.0) - 0.5)
}

fn line(f: &str, t: f64, clk: Option<f32>) -> Rec {
    let pre = clk.map(|c| json!({ "clk": [format!("0x{:08x}", c.to_bits()), "0x0", 1] }));
    serde_json::from_value(json!({ "t": 100.0 + t, "seq": 1, "fn": f, "pre": pre })).unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn lines_with_a_clock_give_the_phase() {
    let lines: Vec<Rec> = (3..9).map(|k| line(DO, f64::from(k) + BEAT + 0.002, Some(50.0 + k as f32 + BEAT as f32))).collect();
    let (p, at) = pinned(&lines);
    assert!(matches!(&p, Phase::Lines { seen: Seen { name: DO, lines: 6, .. }, .. }), "{p:?}");
    assert!(off(at).abs() < 0.011, "{p:?}");
}

#[test]
fn lines_without_a_clock_are_placed_by_their_frame() {
    let lines: Vec<Rec> = (3..9).map(|k| line(ITEMS, f64::from(k) + BEAT + 0.002 + 0.001 * f64::from(k % 2), None)).collect();
    let (p, at) = pinned(&lines);
    assert!(off(at).abs() < 0.011, "{p:?}");
    let Phase::Lines { seen, .. } = &p else { panic!("{p:?}") };
    assert!(seen.spread.abs() < 1e-6, "1 ms apart within their frames: {seen:?}");
}

/// gather8-auto-s8: the line stands before its frame's first record; its own time says a frame too few.
#[test]
fn a_beat_belongs_to_the_frame_of_the_next_record() {
    let lines: Vec<Rec> = (3..9).map(|k| line(ITEMS, f64::from(k) + BEAT + 0.0095, None)).collect();
    let Phase::Lines { at, width, .. } = phase(&lines, &clocks(), 100.0, Some(50.0)) else { panic!("no phase") };
    assert!((width - 0.01).abs() < 1e-4 && (off(Some(at)) - 0.005).abs() < 1e-4, "{at} {width}");
}

#[test]
fn one_line_off_the_others_phase_pins_nothing() {
    let mut lines: Vec<Rec> = (3..9).map(|k| line(ITEMS, f64::from(k) + BEAT + 0.002, None)).collect();
    lines.push(line(ITEMS, 9.0 + BEAT + 0.052, None));
    let (p, at) = pinned(&lines);
    assert!(matches!(p, Phase::Disagree(Seen { lines: 7, .. })), "{p:?}");
    assert_eq!(at, None);
}

#[test]
fn a_single_line_pins_and_says_so() {
    let (p, at) = pinned(&[line(ITEMS, 3.402, None)]);
    assert!(off(at).abs() < 0.011, "{p:?}");
    assert!(p.to_string().contains("1 line, not cross-checked"), "{p}");
}

/// `SaveRestore.Load`'s call, seconds before the first frame, off the phase.
#[test]
fn a_line_before_the_first_frame_is_not_used() {
    let (p, at) = pinned(&[line(ITEMS, -7.3, None), line(ITEMS, 3.402, None)]);
    assert!(off(at).abs() < 0.011, "{p:?}");
    assert_eq!(pinned(&[line(ITEMS, -7.3, None)]), (Phase::Unusable, None));
}

#[test]
fn no_line_pins_nothing() {
    assert_eq!(pinned(&[line("BasePlayer.OnDied", 3.4, None)]), (Phase::NoLine, None));
}
