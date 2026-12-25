use rsf_server::determinism::census;
use rsf_server::rand::UnityRandom;

fn ahead(s: [u32; 4], n: usize) -> [u32; 4] {
    let mut g = UnityRandom::from_state(s);
    (0..n).for_each(|_| _ = g.next_u32());
    g.s
}

/// An outer call longer than 65,536 draws (a 250-attempt SubFill) keeps the draws its nested calls don't own.
#[test]
fn long_record_keeps_its_own_draws() {
    let s0 = [1, 2, 3, 4];
    let (inner0, inner1, end) = (ahead(s0, 10), ahead(s0, 70_010), ahead(s0, 70_020));
    let rec = |site: &str, a: [u32; 4], b: [u32; 4]| {
        serde_json::json!({ "f": 5, "site": site, "s0": a, "s1": b }).to_string()
    };
    let dir = std::env::temp_dir().join(format!("rsf-census-reach-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("det-rand.jsonl");
    std::fs::write(&file, [rec("Inner.Draw", inner0, inner1), rec("Outer.Fill", s0, end)].join("\n")).unwrap();
    let draws = census::load(&file);
    std::fs::remove_dir_all(&dir).unwrap();
    let draws = draws.unwrap();
    let count = |site: &str| draws.iter().filter(|d| d.site == site).count();
    assert_eq!((count("Inner.Draw"), count("Outer.Fill")), (70_000, 20));
    assert_eq!(draws.first().map(|d| (d.site.as_str(), d.s0)), Some(("Outer.Fill", s0)));
}

fn line(f: Option<i64>, site: &str, s0: [u32; 4], s1: [u32; 4], ent: u64) -> String {
    let mut v = serde_json::json!({ "site": site, "s0": s0, "s1": s1, "ent": ent });
    if let Some(f) = f {
        v["f"] = f.into();
    }
    v.to_string()
}

/// `det` as det-rand.jsonl and `rand` as rand.jsonl in a fresh dir, loaded.
fn load_pair(tag: &str, det: &[String], rand: &[String]) -> Result<Vec<census::Draw>, String> {
    let dir = std::env::temp_dir().join(format!("rsf-census-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("det-rand.jsonl"), det.join("\n")).unwrap();
    std::fs::write(dir.join("rand.jsonl"), rand.join("\n")).unwrap();
    let draws = census::load(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    draws
}

/// det-rand's records match rand.jsonl's calls in order (a repeated state pairs with its own
/// later call), keys stay `Inner.Method`, and the calls det-rand never hooks re-key the draws
/// they hold or add theirs, unspanned, in the frame of the next match.
#[test]
fn rand_jsonl_refines_the_census() {
    let s = [1, 2, 3, 4];
    let (a1, a2, a3, a4) = (ahead(s, 2), ahead(s, 4), ahead(s, 5), ahead(s, 7));
    let (b0, b1) = (ahead(s, 100), ahead(s, 103));
    let det = [
        line(Some(1), "State_Drift.OnStateEnter", s, a1, 0),
        line(Some(2), "Brain.Think", a1, a4, 0),
        line(Some(9), "State_Drift.OnStateEnter", s, a1, 0),
    ];
    let rand = [
        line(None, "JellyfishFSM+State_Drift.OnStateEnter", s, a1, 0),
        line(None, "ArrayEx.GetRandom", a2, a3, 42),
        line(None, "Brain.Think", a1, a4, 0),
        line(None, "SeaTurtleFSM+State_Idle.Tick", b0, b1, 0),
        line(None, "JellyfishFSM+State_Drift.OnStateEnter", s, a1, 0),
    ];
    let draws = load_pair("refine", &det, &rand).unwrap();
    let got: Vec<(i64, &str, u64, bool)> = draws.iter().map(|d| (d.f, d.site.as_str(), d.ent, d.unspanned)).collect();
    let (drift, think) = ((1, "State_Drift.OnStateEnter", 0, false), (2, "Brain.Think", 0, false));
    let idle = (9, "State_Idle.Tick", 0, true);
    assert_eq!(got, [drift, drift, think, think, (2, "ArrayEx.GetRandom", 42, false), think, think, idle, idle, idle]);
    assert!(draws.iter().all(|d| d.key == d.site));
    assert_eq!(draws[7].s0, b0);
}

/// A frame's last unhooked call keeps that frame though the next match is a later frame's: the
/// frame wrapper's record holds its draws.
#[test]
fn a_frames_last_call_is_not_the_next_matchs_frame() {
    let s = [11, 12, 13, 14];
    let (a1, a2, a3) = (ahead(s, 1), ahead(s, 2), ahead(s, 3));
    let det = [
        line(Some(1), "Brain.Think", s, a1, 0),
        line(Some(1), "ServerMgr.Update", s, a2, 0),
        line(Some(2), "Brain.Think", a2, a3, 0),
    ];
    let rand = [
        line(None, "Brain.Think", s, a1, 0),
        line(None, "ArrayEx.GetRandom", a1, a2, 42),
        line(None, "Brain.Think", a2, a3, 0),
    ];
    let draws = load_pair("last-call", &det, &rand).unwrap();
    let got: Vec<(i64, &str, bool)> = draws.iter().map(|d| (d.f, d.site.as_str(), d.unspanned)).collect();
    assert_eq!(got, [(1, "Brain.Think", false), (1, "ArrayEx.GetRandom", false), (2, "Brain.Think", false)]);
}

/// A record at a site rand.jsonl logs must match one of its calls; one at a site it never logs
/// (a det-only frame wrapper, an unpatched site) is a gap.
#[test]
fn unmatched_record_at_a_logged_site_fails() {
    let s = [5, 6, 7, 8];
    let (a1, a2) = (ahead(s, 3), ahead(s, 6));
    let gap = line(Some(0), "ServerMgr.Update", s, a2, 0);
    let rand = [line(None, "Brain.Think", s, a1, 0)];
    assert!(load_pair("gap", &[line(Some(0), "Brain.Think", s, a1, 0), gap.clone()], &rand).is_ok());
    let err = load_pair("miss", &[line(Some(0), "Brain.Think", a1, a2, 0), gap], &rand).unwrap_err();
    assert!(err.contains("1 det records at logged sites match no call"), "{err}");
}

/// A randomized invoke re-registered after its run (PuzzleReset.ResetTimer) lists a next due no
/// jitter reaches: its DoTick draw is still its own, keyed by position.
#[test]
fn reregistered_invoke_keys_its_jitter() {
    let s = [9, 10, 11, 12];
    let dir = std::env::temp_dir().join(format!("rsf-census-rereg-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("det-rand.jsonl"), line(Some(1), census::DO_TICK, s, ahead(s, 1), 0)).unwrap();
    let log = |f: i64, due: f32| format!("{f} InvokeHandler 0 {due} PuzzleReset.ResetTick PuzzleReset 0 10 0.5 /p@1");
    std::fs::write(dir.join("det-invokes.txt"), [log(0, 0.03125), log(1, 0.03125), log(9, 3.0)].join("\n")).unwrap();
    let draws = census::load(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    let draws = draws.unwrap();
    let key = census::jitter_key("PuzzleReset.ResetTick", census::place_id("/p@1"));
    assert_eq!(draws.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), [key.as_str()]);
}

/// An unchecked run's draw that happens to give a later run's next due stays its own: both runs
/// drew, and taking it for the later one would leave the first without a draw.
#[test]
fn chance_fit_takes_no_other_runs_draw() {
    let (due, repeat, random) = (4096.0_f32, 0.095_f32, 0.005_f32);
    let f = 131_072_i64;
    let base = rsf_server::entity::invoke_handler::reschedule(due, due, repeat);
    let next = |st| base + UnityRandom::from_state(st).range(-random, random);
    let start = [21, 22, 23, 24];
    let s = (0..).map(|i| ahead(start, i)).find(|&s| next(s) == next(ahead(s, 1))).unwrap();
    let npt = "BaseEntity.NetworkPositionTick";
    let log = |f: i64, id: u64, d: f32, repeat: f32| format!("{f} InvokeHandler 0 {d} {npt} E {id} {repeat} {random} /p@{id}");
    let lines = [log(0, 9, due, repeat), log(f, 1, f32::NAN, 0.0), log(f, 2, due, repeat), log(f + 4, 2, next(s), repeat)];
    let dir = std::env::temp_dir().join(format!("rsf-census-chance-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("det-rand.jsonl"), line(Some(f), census::DO_TICK, s, ahead(s, 2), 0)).unwrap();
    std::fs::write(dir.join("det-invokes.txt"), lines.join("\n")).unwrap();
    let draws = census::load(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    let keys: Vec<String> = draws.unwrap().into_iter().map(|d| d.key).collect();
    assert_eq!(keys, [census::jitter_key(npt, 1), census::jitter_key(npt, 2)]);
}

/// The frame and key of each DoTick draw, for `det` records `(frame, state, draws)` and the twins'
/// (one place, `PuzzleReset 0`) listed `(frame, due)`.
fn twin_labels(tag: &str, det: &[(i64, [u32; 4], usize)], listed: &[(i64, f32)]) -> Vec<(i64, bool)> {
    let dir = std::env::temp_dir().join(format!("rsf-census-twins-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let recs: Vec<String> = det.iter().map(|&(f, s, n)| line(Some(f), census::DO_TICK, s, ahead(s, n), 0)).collect();
    let rows: Vec<String> = listed.iter().map(|(f, due)| format!("{f} InvokeHandler 0 {due} PuzzleReset.ResetTick PuzzleReset 0 10 1 /p@1")).collect();
    std::fs::write(dir.join("det-rand.jsonl"), recs.join("\n")).unwrap();
    std::fs::write(dir.join("det-invokes.txt"), rows.join("\n")).unwrap();
    let draws = census::load(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    let key = census::jitter_key("PuzzleReset.ResetTick", census::place_id("/p@1"));
    let draws = draws.unwrap();
    assert!(draws.iter().all(|d| d.key == key || d.key == census::DO_TICK));
    draws.iter().map(|d| (d.f, d.key == key)).collect()
}

/// The next due that a twin's run at frame `f`, due `due`, lists after the draw at `s`.
fn twin_next(f: i64, due: f32, s: [u32; 4]) -> f32 {
    let base = rsf_server::entity::invoke_handler::reschedule(f as f32 / 32.0, due, 10.0);
    base + UnityRandom::from_state(s).range(-1.0, 1.0)
}

/// Two senders under one key: each run's draw is the one that gives one of the key's later dues, whichever
/// comes first in the log; one that gives none of them, or one that two rows list, stays unlabelled.
#[test]
fn twins_own_only_a_draw_that_gives_one_later_due() {
    let (a, b) = ((1, 0.03125_f32), (5, 0.15625_f32));
    let s = [31, 32, 33, 34];
    let first = twin_next(a.0, a.1, s);
    let t = (1..).map(|i| ahead(s, i)).find(|&t| twin_next(b.0, b.1, t) < first).unwrap();
    let second = twin_next(b.0, b.1, t);
    let det = [(a.0, s, 1), (b.0, t, 1)];
    let labels = |tag, x, y| twin_labels(tag, &det, &[(0, a.1), (0, b.1), a, b, (400, x), (420, y)]);
    assert_eq!(labels("one", second, first), [(1, true), (5, true)]);
    assert_eq!(labels("neither", second, first + 0.001), [(1, false), (5, true)]);
    assert_eq!(labels("both", first, first), [(1, false), (5, false)]);
}

/// Twins due in one frame each take their own draw; a due that two draws of the frame give is neither's.
#[test]
fn twins_of_one_frame_take_a_due_each() {
    let (f, due) = (131_072_i64, 4096.0_f32);
    let next = |s| twin_next(f, due, s);
    let labels = |tag, s, n, x, y| twin_labels(tag, &[(f, s, n)], &[(0, due), (0, due), (f, due), (f, due), (f + 300, x), (f + 340, y)]);
    let s = [41, 42, 43, 44];
    let (x, y) = (next(s), next(ahead(s, 1)));
    assert_ne!(x, y);
    assert_eq!(labels("frame", s, 2, y, x), [(f, true), (f, true)]);
    let same = (0..).map(|i| ahead(s, i)).find(|&s| next(s) == next(ahead(s, 1))).unwrap();
    assert_eq!(labels("chance", same, 2, next(same), next(same) + 0.25), [(f, false), (f, false)]);
}

/// A sender killed earlier in the frame is still listed but never draws: the next invoke keeps
/// its own checked draw.
#[test]
fn killed_sender_takes_no_draw() {
    let s = [13, 14, 15, 16];
    let (due, repeat, random) = (0.03125_f32, 0.095_f32, 0.005_f32);
    let base = rsf_server::entity::invoke_handler::reschedule(due, due, repeat);
    let next = |st| base + UnityRandom::from_state(st).range(-random, random);
    let npt = "BaseEntity.NetworkPositionTick";
    let log = |f: i64, id: u64, d: f32| format!("{f} InvokeHandler 0 {d} {npt} E {id} {repeat} {random} /p@1");
    let mut lines: Vec<String> = [0, 1].iter().flat_map(|&f| (1..=3).map(move |id| log(f, id, due))).collect();
    lines.extend([log(4, 1, next(s)), log(4, 3, next(ahead(s, 1)))]);
    let dir = std::env::temp_dir().join(format!("rsf-census-killed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("det-rand.jsonl"), line(Some(1), census::DO_TICK, s, ahead(s, 2), 0)).unwrap();
    std::fs::write(dir.join("det-invokes.txt"), lines.join("\n")).unwrap();
    let draws = census::load(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    let keys: Vec<String> = draws.unwrap().into_iter().map(|d| d.key).collect();
    assert_eq!(keys, [census::jitter_key(npt, 1), census::jitter_key(npt, 3)]);
}
