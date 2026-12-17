//! `recheck SEED INPUTS OUT [--only F,…]`: the batch's own vectors through vanilla once more, all fns mixed in an order
//! drawn from SEED (0: as they are), each answer against the one on file. An answer that moves took something from
//! the inputs before it (docs/oracle/BATCH.md § Order). `OUT` gets `fn, line, same|differs|threw|crashed, detail` per
//! input; a rerun goes on after the input that killed the last one.

use std::io::{BufRead, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use rsf_vectors::format::parse;

use crate::inputs::Rng;
use crate::mono::Mono;
use crate::standins::answer;
use crate::vfuzz::synth;
use crate::vport::MonoPort;

/// One vector: its file, line number and byte offset.
struct Input {
    file: usize,
    line: usize,
    at: u64,
}

fn index(files: &[PathBuf]) -> Result<Vec<Input>, String> {
    let mut out = Vec::new();
    for (file, p) in files.iter().enumerate() {
        let mut r = std::io::BufReader::new(std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?);
        let (mut at, mut buf) = (0, Vec::new());
        for line in 0.. {
            buf.clear();
            let n = r.read_until(b'\n', &mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.push(Input { file, line, at });
            at += n as u64;
        }
    }
    Ok(out)
}

fn read(p: &Path, at: u64) -> Result<String, String> {
    let go = || {
        let mut f = std::fs::File::open(p)?;
        f.seek(SeekFrom::Start(at))?;
        let mut line = String::new();
        std::io::BufReader::new(f).read_line(&mut line)?;
        Ok(line)
    };
    go().map_err(|e: std::io::Error| format!("{}: {e}", p.display()))
}

/// The verdict on one input, and what moved.
fn one(oracle: &MonoPort, line: &str) -> Result<(&'static str, String), String> {
    let v = parse(line, Path::new(""))?;
    Ok(match oracle.replay(&v) {
        Err(e) => ("threw", e),
        Ok(r) => {
            // through text, as the one on file went
            let text = serde_json::to_string(&synth(&v, &r.before, &r.after)).map_err(|e| e.to_string())?;
            let (was, now) = (answer(&v), answer(&parse(&text, Path::new(""))?));
            if was == now { ("same", String::new()) } else { ("differs", format!("{was} → {now}").chars().take(400).collect()) }
        }
    })
}

pub fn run(m: &Mono, seed: u64, args: Vec<String>) -> Result<bool, String> {
    let usage = "recheck SEED INPUTS OUT [--only F,…]";
    let (inputs, out, only) = match &args[..] {
        [i, o] => (i, o, Vec::new()),
        [i, o, flag, fs] if flag == "--only" => (i, o, fs.split(',').map(|f| format!("{f}.jsonl")).collect()),
        _ => return Err(usage.into()),
    };
    let dir = std::fs::read_dir(Path::new(inputs).join("vectors")).map_err(|e| format!("{inputs}: {e}"))?;
    let wanted = |p: &PathBuf| only.is_empty() || p.file_name().is_some_and(|n| only.iter().any(|o| n == o.as_str()));
    let mut files: Vec<PathBuf> = dir.filter_map(|e| Some(e.ok()?.path())).filter(wanted).collect();
    files.sort();
    let mut order = index(&files)?;
    if seed != 0 {
        let mut r = Rng::new(seed);
        (1..order.len()).rev().for_each(|i| order.swap(i, r.below(i as u64 + 1) as usize));
    }
    let name = |i: &Input| format!("{}\t{}", files[i.file].file_stem().unwrap_or_default().to_string_lossy(), i.line);
    let died = Path::new(out).exists();
    let done = std::fs::read_to_string(out).map_or(0, |t| t.lines().count());
    let mut log = std::fs::OpenOptions::new().create(true).append(true).open(out).map_err(|e| format!("{out}: {e}"))?;
    let mut put = |i: &Input, verdict: &str, detail: &str| writeln!(log, "{}\t{verdict}\t{}", name(i), detail.replace(['\n', '\t'], " ")).map_err(|e| format!("{out}: {e}"));
    if let Some(i) = order.get(done).filter(|_| died) {
        put(i, "crashed", "")?;
    }
    let oracle = MonoPort { m, only: Vec::new() };
    for i in order.iter().skip(done + usize::from(died)) {
        let (verdict, detail) = one(&oracle, &read(&files[i.file], i.at)?)?;
        put(i, verdict, &detail)?;
    }
    println!("recheck: {} inputs of {} fns", order.len(), files.len());
    Ok(true)
}
