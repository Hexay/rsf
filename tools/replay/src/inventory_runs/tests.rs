use serde_json::json;

use super::*;

const START: f32 = 600.0;

/// 200 frames a second from capture second 1000, `Time.time` 600.
fn clocks() -> Vec<clock_ticks::Rec> {
    (0..6000).map(|k| k as f32 / 200.0).map(|t| clock_ticks::Rec { t: 1000.0 + f64::from(t), tt: Some((START + t).to_bits()), clock: "spoil".into(), ..Default::default() }).collect()
}

fn rec(f: &str, t: f64, user: Option<u64>, delta: &str) -> Rec {
    serde_json::from_value(json!({ "t": 1000.0 + t, "seq": 1, "fn": f, "user": user, "v": { "delta": delta } })).unwrap_or_else(|e| panic!("{e}"))
}

/// A wake in frame `at` (read before the frame's own record) and vanilla's lines until `end` seconds.
fn wake(user: u64, at: usize, repeat: f32, end: f32) -> (Vec<Rec>, Vec<f32>) {
    let frames = Frames::new(&clocks());
    let mut due = frames.times[at] + FIRST;
    let (mut lines, mut ran) = (vec![rec(WAKE, at as f64 / 200.0 - 0.0005, Some(user), "")], Vec::new());
    loop {
        let now = frames.times[frames.first_from(due)];
        if now - START > end {
            return (lines, ran);
        }
        lines.push(rec(RUN, f64::from(now - START) + 0.001, None, DELTA));
        ran.push(now);
        due = reschedule(now, due, repeat);
    }
}

#[test]
fn unnamed_lines_go_to_the_wakes_whose_repeat_they_fit() {
    let ((mut lines, a), (b_lines, b), (c_lines, c)) = (wake(1, 100, 0.0993, 25.0), wake(2, 340, 0.1004, 25.0), wake(1, 5200, 0.1, 29.0));
    lines.extend(b_lines);
    lines.extend(c_lines);
    lines.push(rec(RUN, 3.3, None, "0x00000000"));
    let want = BTreeMap::from([(1, [a, c].concat()), (2, b)]);
    assert_eq!(runs(&lines, &clocks()), Runs::All(want));
}

#[test]
fn a_line_without_a_wake_pins_nothing() {
    let (mut lines, _) = wake(1, 100, 0.0993, 25.0);
    lines.push(rec(RUN, 27.0, None, DELTA));
    assert_eq!(runs(&lines, &clocks()), Runs::Unexplained(1));
    let mut ct = clock_ticks::clock_ticks(&[], 0.0);
    pin(&mut ct, Some(&lines), &clocks(), 1000.0, &[]);
    assert!(!ct.kinds.contains_key(KIND));
}

/// inv3-corpseuids-s8: `StartSleeping` cancels the invoke, though another player's lines go on on the same grid.
#[test]
fn a_wakes_runs_end_when_its_player_sleeps() {
    let ((mut lines, long), (short_lines, short)) = (wake(2, 100, 0.1, 25.0), wake(1, 100, 0.1, 10.0));
    lines.extend(short_lines);
    lines.push(rec(SLEEP, 10.003, Some(1), ""));
    assert_eq!(runs(&lines, &clocks()), Runs::All(BTreeMap::from([(1, short), (2, long)])));
}

/// deaths4-sleeperwound-s23: a sleeper's death wakes it too; dead, it writes no line until its respawn.
#[test]
fn a_sleeper_woken_by_its_death_has_no_runs() {
    let (mut lines, ran) = wake(2, 100, 0.1, 25.0);
    let woken = lines[0].t;
    for f in [DEATH, WAKE] {
        lines.push(Rec { t: woken, ..rec(f, 0.0, Some(1), "") });
    }
    assert_eq!(runs(&lines, &clocks()), Runs::All(BTreeMap::from([(2, ran)])));
}

/// Vanilla reads a frame's packets before its invokes.
#[test]
fn a_run_names_the_last_packet_read_before_it() {
    let (lines, ran) = wake(1, 100, 0.0993, 25.0);
    let start = f64::from(ran[3] - START);
    let mut ct = clock_ticks::clock_ticks(&[], 0.0);
    pin(&mut ct, Some(&lines), &clocks(), 1000.0, &[[start + 0.0007, start + 0.0004], [start + 0.002; 2]]);
    let after: Vec<_> = ct.kinds[KIND][&1][2..5].iter().map(|t| t.after).collect();
    assert_eq!(after, [None, Some(start + 0.0004), Some(start + 0.002)]);
    assert!(ct.kinds[KIND][&1].iter().all(|t| t.ran == Some(t.t)), "and its own time");
}

#[test]
fn a_send_belongs_to_the_frame_of_the_clock_record_before_it() {
    let sent = send_frames(&json!({ "11": [-0.001, 0.0049, 0.0052], "12": [] }), &clocks(), 1000.0);
    let times = |user: &str| sent[user].iter().map(|t| t.map(f32::from_bits)).collect::<Vec<_>>();
    assert_eq!(times("11"), [None, Some(START), Some(START + 0.005)]);
    assert!(times("12").is_empty());
}

#[test]
fn the_taps_own_records_stay() {
    let (lines, _) = wake(1, 100, 0.0993, 25.0);
    let mut clocks = clocks();
    let mut ct = clock_ticks::clock_ticks(&[], 0.0);
    pin(&mut ct, Some(&lines), &clocks, 1000.0, &[]);
    assert!(ct.kinds.contains_key(KIND));
    clocks[7].clock = KIND.into();
    let mut ct = clock_ticks::clock_ticks(&[], 0.0);
    pin(&mut ct, Some(&lines), &clocks, 1000.0, &[]);
    assert!(!ct.kinds.contains_key(KIND));
}
