//! `ai-lives <probe.jsonl> <out.jsonl> [max-ticks]`: keeps the records the FSM oracle reads
//! (life::record::stream) of every BasicAnimalFsm life born in the capture, each cut after
//! `max-ticks` kept ticks (default: all), gate-refused ticks dropped (data/ai-lives/).

use std::io::Write;

use rsf_ai::life;

const TICK: &str = "Rust.Ai.Gen2.FSMComponent.Tick";

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let (Some(src), Some(dst)) = (a.get(1), a.get(2)) else {
        return Err("usage: ai-lives <probe.jsonl> <out.jsonl> [max-ticks]".into());
    };
    let max: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let text = std::fs::read_to_string(src).map_err(|e| format!("{src}: {e}"))?;
    let keep: std::collections::HashSet<u64> = life::by_entity(&text)
        .into_iter()
        .filter_map(|(ent, recs)| {
            let s = life::record::stream(recs);
            life::is_basic_birth(&s).then_some((ent, s))
        })
        .flat_map(|(_, s)| {
            // a tick the refresh gate turned away changes nothing: left out (most of the file)
            let gated = |i: usize| {
                let r: &life::record::Rec = &s[i];
                r.f == TICK
                    && s.get(i + 1).is_none_or(|n| n.depth <= r.depth)
                    && r.pre.get("nextRefreshTime") == r.post.get("nextRefreshTime")
            };
            // only what the oracle walks: ticks, the birth, hurts and deaths with what they call
            let mut inside: Option<i64> = None;
            let walked: Vec<bool> = s
                .iter()
                .map(|r| {
                    if inside.is_some_and(|d| r.depth > d) {
                        return true;
                    }
                    let top = matches!(r.method(), "Tick" | "SetState" | "Hurt" | "OnDied");
                    inside = top.then_some(r.depth);
                    top
                })
                .collect();
            let mut ticks = 0;
            let keep: Vec<u64> = (0..s.len())
                .filter(|&i| walked[i] && !gated(i))
                .take_while(|&i| {
                    ticks += usize::from(s[i].f == TICK);
                    ticks <= max
                })
                .map(|i| s[i].seq)
                .collect();
            keep
        })
        .collect();
    let mut out = std::io::BufWriter::new(std::fs::File::create(dst).map_err(|e| format!("{dst}: {e}"))?);
    let mut n = 0;
    for line in text.lines() {
        let Some(r) = life::record::Rec::parse(line) else { continue };
        if keep.contains(&r.seq) {
            writeln!(out, "{line}").map_err(|e| e.to_string())?;
            n += 1;
        }
    }
    println!("ai-lives: {n} records → {dst}");
    Ok(())
}
