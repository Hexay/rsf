//! Replays tools/uioracle's vectors (the install's Facepunch.Flexbox.dll run over seeded scenarios)
//! and requires every node of every pass to match bit for bit. Format: docs/client/UI-PORT.md § Vectors.
//! `RSF_UI_VECTORS=<file>` replays another file, `RSF_VECTORS=<src>` one scenario.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use serde_json::Value;

const FIELDS: [&str; 6] = ["anchoredPosition.x", "anchoredPosition.y", "sizeDelta.x", "sizeDelta.y", "prefWidth", "prefHeight"];

/// What the client runs with (docs/client/UI-PORT.md § Flexbox guard).
const CLIENT_PASS_CAP: u32 = 1 << 26;

fn first_difference(want: &Value, got: &[Vec<String>]) -> Option<String> {
    for (p, (want_pass, got_pass)) in want.as_array().unwrap().iter().zip(got).enumerate() {
        for (n, (w, g)) in want_pass.as_array().unwrap().iter().zip(got_pass).enumerate() {
            let w = w.as_str().unwrap();
            if w == g {
                continue;
            }
            let field = (0..6).find(|i| w[i * 8..i * 8 + 8] != g[i * 8..i * 8 + 8]);
            return Some(match field {
                Some(i) => {
                    let bits = |s: &str| u32::from_str_radix(&s[i * 8..i * 8 + 8], 16).unwrap();
                    format!("pass {p} node {n} {}: vanilla {:?} ({:08x}), ours {:?} ({:08x})", FIELDS[i], f32::from_bits(bits(w)), bits(w), f32::from_bits(bits(g)), bits(g))
                }
                None => format!("pass {p} node {n} dirty/set-up flags: vanilla {}, ours {}", &w[48..], &g[48..]),
            });
        }
    }
    None
}

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors/ui/flexbox").join(name)
}

/// Every scenario of the file under `cap`; returns the most grow/shrink passes any layout took.
fn check(cap: Option<u32>) -> u32 {
    let file = std::env::var_os("RSF_UI_VECTORS").map_or_else(|| data("FlexElementBase.PerformLayout.jsonl"), PathBuf::from);
    let Ok(text) = std::fs::read_to_string(&file) else {
        eprintln!("SKIPPED: no {} (docs/client/UI-PORT.md § Vectors)", file.display());
        return 0;
    };
    let only = std::env::var("RSF_VECTORS").ok();
    let (mut scenarios, mut rects, mut fails, mut most) = (0, 0, Vec::new(), 0);
    for line in text.lines().filter(|l| !l.is_empty()) {
        let scenario: Value = serde_json::from_str(line).unwrap();
        let src = scenario["src"].as_str().unwrap();
        if only.as_deref().is_some_and(|o| o != src) {
            continue;
        }
        let (got, tree) = common::replay(&scenario, cap);
        assert_eq!(tree.guard_trips, 0, "{src}: the guard cut a layout vanilla finishes");
        most = most.max(tree.max_main_axis_passes);
        scenarios += 1;
        rects += got.iter().map(Vec::len).sum::<usize>();
        if let Some(difference) = first_difference(&scenario["post"], &got) {
            fails.push(format!("{src}: {difference}"));
        }
    }
    // The gate reads `<suite> vectors: N scenarios, … D differ` (CLIENT-AGENT-BRIEF § Queue).
    let suite = if cap.is_some() { "flexbox capped" } else { "flexbox" };
    eprintln!("{suite} vectors: {scenarios} scenarios, {rects} node rects, {} differ, most grow/shrink passes {most}", fails.len());
    for fail in fails.iter().take(12) {
        eprintln!("  {fail}");
    }
    assert!(fails.is_empty(), "{} of {scenarios} scenarios differ from the DLL", fails.len());
    assert!(scenarios > 0, "no vector in {}", file.display());
    most
}

#[test]
fn vectors() {
    check(None);
}

/// The client's guarded entry point changes nothing the DLL can finish.
#[test]
fn vectors_capped() {
    let most = check(Some(CLIENT_PASS_CAP));
    assert!(most < CLIENT_PASS_CAP / 2, "a legitimate layout took {most} passes: too close to the cap");
}

/// FlexTransition (`RSF_UI_TRANSITION_VECTORS=<file>` replays another file).
#[test]
fn transition_vectors() {
    let file = std::env::var_os("RSF_UI_TRANSITION_VECTORS").map_or_else(|| data("FlexTransition.SwitchState.jsonl"), PathBuf::from);
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let only = std::env::var("RSF_VECTORS").ok();
    let (mut scenarios, mut records, mut fails) = (0, 0, Vec::new());
    for line in text.lines().filter(|l| !l.is_empty()) {
        let scenario: Value = serde_json::from_str(line).unwrap();
        let src = scenario["src"].as_str().unwrap();
        if only.as_deref().is_some_and(|o| o != src) {
            continue;
        }
        let got = common::transition::replay(&scenario);
        scenarios += 1;
        records += got.iter().map(Vec::len).sum::<usize>();
        let want = scenario["post"].as_array().unwrap();
        let differs = |(p, (w, g)): (usize, (&Value, &Vec<String>))| {
            let w = w.as_array().unwrap();
            (0..w.len().max(g.len())).find(|&n| w.get(n).and_then(Value::as_str) != g.get(n).map(String::as_str)).map(|n| {
                format!("{src}: pass {p} record {n}: vanilla {}, ours {}", w.get(n).map_or("-", |w| w.as_str().unwrap()), g.get(n).map_or("-", String::as_str))
            })
        };
        fails.extend(want.iter().zip(&got).enumerate().find_map(differs));
    }
    eprintln!("flexbox transition vectors: {scenarios} scenarios, {records} records, {} differ", fails.len());
    for fail in fails.iter().take(12) {
        eprintln!("  {}", &fail[..fail.len().min(300)]);
    }
    assert!(fails.is_empty(), "{} of {scenarios} scenarios differ from the DLL", fails.len());
    assert!(scenarios > 0, "no vector in {}", file.display());
}

fn hang() -> Value {
    serde_json::from_str(std::fs::read_to_string(data("FlexElement.LayoutMainAxis.hang.jsonl")).unwrap().lines().next().unwrap()).unwrap()
}

/// The scenario vanilla never returns from: the guarded tree does, at the first pass that changes nothing, and says so.
#[test]
fn capped_layout_returns_on_the_vanilla_hang() {
    let (post, tree) = common::replay(&hang(), Some(CLIENT_PASS_CAP));
    assert!(tree.guard_trips > 0);
    assert!(tree.max_main_axis_passes < 1 << 16, "the hang was left by the cap, not by the stalled pass: {} passes", tree.max_main_axis_passes);
    assert_eq!(post.len(), 2);
}

/// The cap alone, as the backstop for a loop that cycles without stalling.
#[test]
fn cap_alone_bounds_the_loop() {
    let (_, tree) = common::replay(&hang(), Some(3));
    assert!(tree.guard_trips > 0);
    assert!(tree.max_main_axis_passes <= 3);
}

/// Faithful mode keeps vanilla's non-termination: no result within the oracle's own watchdog-scale wait.
#[test]
fn faithful_layout_hangs_like_vanilla() {
    let (done, wait) = mpsc::channel();
    std::thread::spawn(move || {
        common::replay(&hang(), None);
        done.send(()).ok();
    });
    assert!(wait.recv_timeout(Duration::from_millis(400)).is_err(), "the faithful port finished a layout the DLL never does");
}
