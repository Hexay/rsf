#![allow(clippy::unwrap_used)]

use super::*;
use crate::check::Observed;

/// `A.ok` passes returning 1, `A.sees` skips saying whether `A.callee` is probed, others aren't ported.
struct Toy;

impl Port for Toy {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        match v.f.as_str() {
            "A.ok" => Some(Ok(Observed { ret: Some(1.into()), ..Observed::default() })),
            "A.sees" => Some(Err(format!("unported: {}", probed.contains("A.callee")))),
            _ => None,
        }
    }
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rsf-board-{name}-{}", std::process::id()));
    std::fs::create_dir_all(d.join("set")).unwrap();
    for f in ["A.ok", "A.sees", "A.zzz"] {
        let calls = if f == "A.ok" { json!([{ "fn": "A.callee", "ent": null }]) } else { json!([]) };
        let v = |i| json!({ "fn": f, "ent": null, "ret": 1, "src": format!("r1#{i}"), "pre": {}, "post": {}, "calls": calls, "partial": true });
        std::fs::write(d.join(format!("set/{f}.jsonl")), format!("{}\n{}\n", v(1), v(2))).unwrap();
    }
    d
}

fn records(out: &Path) -> Vec<Value> {
    std::fs::read_to_string(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn a_leg_records_what_it_has_a_body_for_and_counts_the_rest() {
    let d = dir("full");
    let out = d.join("o.jsonl");
    let sets = format!("s={}", d.join("set").display());
    run(&out, &sets, None, &Toy).unwrap();
    let r = records(&out);
    assert_eq!(r.len(), 5);
    assert_eq!((r[0]["k"].as_str(), r[0]["o"].as_str(), r[0]["p"].as_u64()), (Some("s/A.ok.jsonl"), Some("pass"), Some(1)));
    assert_eq!(r[2]["w"], "unported: true", "another fn's recorded callee of the same run is in the probe set");
    assert_eq!((r[4]["end"].as_u64(), r[4]["files"]["s/A.zzz.jsonl"].as_u64()), (Some(4), Some(2)));
    run(&out, &sets, None, &Toy).unwrap();
    assert_eq!(records(&out).len(), 5, "a complete leg doesn't run again");
}

#[test]
fn only_runs_the_named_vectors_with_the_whole_probe_set() {
    let d = dir("only");
    let (out, only) = (d.join("o.jsonl"), d.join("only"));
    std::fs::write(&only, "s/A.sees.jsonl\tr1#2\n").unwrap();
    run(&out, &format!("s={}", d.join("set").display()), Some(&only), &Toy).unwrap();
    let r = records(&out);
    assert_eq!((r.len(), r[0]["s"].as_str(), r[0]["w"].as_str()), (2, Some("r1#2"), Some("unported: true")));
}

#[test]
fn a_dead_leg_resumes_after_the_vector_that_killed_it() {
    let d = dir("dead");
    let out = d.join("o.jsonl");
    let sets = format!("s={}", d.join("set").display());
    let log = Log::open(&out).unwrap().unwrap();
    log.at(1).unwrap();
    std::fs::write(&out, "{\"k\":\"s/A.ok.jsonl\",\"s\":\"r1#1\",\"o\":\"pass\"}\n{\"k\":\"s/A.o").unwrap();
    run(&out, &sets, None, &Toy).unwrap();
    let text = std::fs::read_to_string(&out).unwrap();
    let r: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    assert_eq!((r[1]["s"].as_str(), r[1]["o"].as_str()), (Some("r1#2"), Some("crash")));
    assert_eq!((r.len(), r[4]["end"].as_u64()), (5, Some(4)));
}
