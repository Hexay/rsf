//! What the board says when a log is missing, short, or from a dead leg: never a pass.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use serde_json::{Value, json};

use super::judge::{State, side};
use super::load::run;

/// A run of two legs over `A.b`, a bool fn (3 vectors); `None` = the leg left no file.
fn board(name: &str, legs: [Option<Vec<Value>>; 2]) -> (State, Vec<String>, Vec<String>) {
    let d: PathBuf = std::env::temp_dir().join(format!("porttags-board-{name}-{}", std::process::id()));
    std::fs::create_dir_all(d.join("set")).unwrap();
    std::fs::write(d.join("set/A.b.jsonl"), "{}\n{}\n\n{}\n").unwrap();
    let meta = json!({ "sha": "HEAD", "sets": { "s": d.join("set") }, "legs": { "x": "hand", "y": "hand" }, "only": null });
    std::fs::write(d.join("run.json"), meta.to_string()).unwrap();
    for (leg, recs) in ["x", "y"].iter().zip(legs) {
        let Some(recs) = recs else { continue };
        let text: String = recs.iter().map(|r| format!("{r}\n")).collect();
        std::fs::write(d.join(format!("{leg}.jsonl")), text).unwrap();
    }
    let r = run(d.to_str().unwrap());
    std::fs::remove_dir_all(&d).unwrap();
    let r = r.unwrap();
    let j = side(&r, &r.hand, "hand").remove("A.b").unwrap();
    (j.state, j.causes.into_keys().collect(), r.hand.missing.clone())
}

fn pass(i: usize, ret: &str) -> Value {
    json!({ "k": "s/A.b.jsonl", "s": format!("r#{i}"), "o": "pass", "p": 1, "r": ret == "a" })
}

fn rec(i: usize, o: &str, w: &str) -> Value {
    json!({ "k": "s/A.b.jsonl", "s": format!("r#{i}"), "o": o, "w": w })
}

fn end(n: usize) -> Value {
    json!({ "end": n, "files": { "s/A.b.jsonl": 3 } })
}

fn passes() -> Vec<Value> {
    vec![pass(1, "a"), pass(2, "b"), pass(3, "a"), end(3)]
}

#[test]
fn every_vector_passing_with_two_outcomes_is_verified() {
    assert_eq!(board("ok", [Some(passes()), Some(vec![end(0)])]).0, State::Verified);
    assert_eq!(board("one", [Some(vec![pass(1, "a"), pass(2, "a"), pass(3, "a"), end(3)]), Some(vec![end(0)])]).0, State::OneOutcome);
}

#[test]
fn passes_with_effects_the_harness_cant_see_have_their_own_state() {
    let weak = |why: &str| {
        let mut v: Vec<Value> = (1..4).map(|i| json!({ "k": "s/A.b.jsonl", "s": format!("r#{i}"), "o": "pass", "p": 0, "n": why })).collect();
        v.push(end(3));
        v
    };
    let (s, causes, _) = board("unseen", [Some(weak("effects unchecked: callees")), Some(vec![end(0)])]);
    assert_eq!((s, causes), (State::Unchecked, vec!["effects unchecked: callees".to_owned()]));
    assert_eq!(board("weak", [Some(weak("only save drift")), Some(vec![end(0)])]).0, State::Weak);
    assert_eq!(board("seen", [Some(weak("effects unchecked: callees")), Some(passes())]).0, State::Verified, "another harness sees them");
}

#[test]
fn a_record_in_doubt_neither_proves_nor_fails() {
    let doubt = |i: usize, o: &str| json!({ "k": "s/A.b.jsonl", "s": format!("r#{i}"), "o": o, "p": 0, "u": true });
    let mixed = vec![pass(1, "a"), pass(2, "b"), doubt(3, "fail"), end(3)];
    assert_eq!(board("doubt", [Some(mixed), Some(vec![end(0)])]).0, State::Verified);
    let all = vec![doubt(1, "pass"), doubt(2, "pass"), doubt(3, "fail"), end(3)];
    let (s, causes, _) = board("doubts", [Some(all), Some(vec![end(0)])]);
    assert_eq!((s, causes), (State::Weak, vec!["untrusted record".to_owned()]));
}

#[test]
fn a_vector_nobody_answered_is_unknown_when_a_leg_is_missing_and_bodyless_when_none_is() {
    let two = vec![pass(1, "a"), pass(2, "b"), end(2)];
    let (s, causes, missing) = board("gone", [Some(two.clone()), None]);
    assert_eq!((s, causes), (State::Unknown, vec!["a harness didn't finish".to_owned()]));
    assert_eq!(missing, ["y (no records)"]);
    assert_eq!(board("whole", [Some(two), Some(vec![end(0)])]).0, State::Partly);
}

#[test]
fn a_leg_cut_short_counts_as_missing() {
    let mut cut = passes();
    cut.remove(2);
    assert_eq!(board("lost", [Some(cut), Some(vec![end(0)])]).0, State::Unknown, "a record lost before the end line");
    assert_eq!(board("noend", [Some(vec![pass(1, "a"), pass(2, "b")]), Some(vec![end(0)])]).0, State::Unknown);
    let few = vec![pass(1, "a"), pass(2, "b"), json!({ "end": 2, "files": { "s/A.b.jsonl": 2 } })];
    assert_eq!(board("few", [Some(few), Some(vec![end(0)])]).0, State::Unknown, "the leg read another vector file");
}

#[test]
fn a_skip_is_unknown_while_the_leg_that_may_hold_the_body_is_missing() {
    let skips = || vec![rec(1, "skip", "no-invoker: x"), rec(2, "skip", "no-invoker: x"), rec(3, "skip", "no-invoker: x"), end(3)];
    assert_eq!(board("skips", [Some(skips()), None]).0, State::Unknown);
    assert_eq!(board("skipw", [Some(skips()), Some(vec![end(0)])]).0, State::CantRun);
    assert_eq!(board("other", [Some(skips()), Some(passes())]).0, State::Verified, "another harness runs it");
}

#[test]
fn a_difference_on_an_incomplete_bench_is_neither_a_fail_nor_a_pass() {
    let recs = || vec![pass(1, "a"), pass(2, "b"), rec(3, "failu", "pre Door.flags: not settable; ret: vanilla 1 ours 2"), end(3)];
    let (s, causes, _) = board("unbuilt", [Some(recs()), Some(vec![end(0)])]);
    assert_eq!((s, causes), (State::Unbuilt, vec!["not-settable: *.flags".to_owned()]));
    let fails = vec![rec(1, "fail", "ret: vanilla 1 ours 2"), end(1)];
    assert_eq!(board("unbuiltf", [Some(recs()), Some(fails)]).0, State::Fails);
}

#[test]
fn a_crash_beats_a_pass_and_a_fail_beats_both() {
    let crash = Some(vec![rec(1, "crash", "died"), end(1)]);
    assert_eq!(board("crash", [Some(passes()), crash.clone()]).0, State::Unknown);
    let fails = Some(vec![rec(1, "crash", "died"), rec(2, "fail", "ret: vanilla 1 ours 2"), pass(3, "a"), end(3)]);
    assert_eq!(board("fail", [Some(passes()), fails]).0, State::Fails);
    assert_eq!(board("odd", [Some(passes()), Some(vec![rec(1, "new-word", ""), end(1)])]).0, State::Unknown);
}
