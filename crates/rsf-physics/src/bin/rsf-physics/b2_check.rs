//! `b2-check --oracle <physx_oracle> [--seeds N] [--ops N] [--every K] [--seed S] [--so UnityPlayer.so]`:
//! random create/destroy/move sequences on `pruner_b2::B2Tree` and on UnityPlayer.so's own b2 tree
//! (tools/unity-native `b*` lines); compares every returned proxy, and every K ops (and the last) an FNV-1a hash
//! of the header and the whole node array; on the first difference per seed prints the differing nodes.

use std::io::{BufRead, BufReader, Write};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};

use rsf_physics::pruner_b2::{B2Node, B2Tree, Bounds};

use super::box_check::{Rng, hex};
use super::{flag, required};

struct Oracle {
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Oracle {
    fn ask(&mut self, line: &str) -> Result<String, String> {
        writeln!(self.stdin, "{line}").map_err(|e| e.to_string())?;
        self.stdin.flush().map_err(|e| e.to_string())?;
        let mut s = String::new();
        self.stdout.read_line(&mut s).map_err(|e| e.to_string())?;
        Ok(s.trim().to_string())
    }

    fn dump(&mut self) -> Result<Vec<String>, String> {
        let mut lines = vec![self.ask("bq")?];
        loop {
            let mut s = String::new();
            self.stdout.read_line(&mut s).map_err(|e| e.to_string())?;
            if s.trim() == "end" || s.is_empty() {
                return Ok(lines);
            }
            lines.push(s.trim().to_string());
        }
    }
}

fn fnv(t: &B2Tree) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut eat = |b: &[u8]| b.iter().for_each(|x| h = (h ^ *x as u64).wrapping_mul(0x100_0000_01b3));
    for v in [t.root, t.count, t.nodes.len() as i32, t.proxies, t.free] {
        eat(&v.to_le_bytes());
    }
    for n in &t.nodes {
        n.min.iter().chain(&n.max).for_each(|f| eat(&f.to_bits().to_le_bytes()));
        [n.c1, n.c2, n.parent].iter().for_each(|v| eat(&v.to_le_bytes()));
        eat(&n.height.to_le_bytes());
        eat(&n.flags.to_le_bytes());
    }
    h
}

fn line(i: usize, n: &B2Node) -> String {
    let w = hex(&[n.min[0], n.min[1], n.min[2], n.max[0], n.max[1], n.max[2]]);
    format!("{i} {w} {} {} {} {} {}", n.c1, n.c2, n.parent, n.height, n.flags)
}

/// Boxes that make ties: a coarse integer grid, repeats, zero sizes, and world-scale coordinates.
fn bounds(r: &mut Rng, mode: u32, last: Bounds) -> Bounds {
    let b = |c: [f32; 3], e: [f32; 3]| -> Bounds { (std::array::from_fn(|i| c[i] - e[i]), std::array::from_fn(|i| c[i] + e[i])) };
    match mode {
        0 => {
            let g = |r: &mut Rng| (r.range(0.0, 12.0) as i32) as f32;
            let e = [0.5, 1.0, 2.0][(r.next() * 3.0) as usize % 3];
            b([g(r), g(r), g(r)], [e; 3])
        }
        1 if r.next() < 0.3 => last,
        1 => b([r.range(-50.0, 50.0), r.range(0.0, 20.0), r.range(-50.0, 50.0)], [0.0, r.range(0.0, 3.0), 0.0]),
        2 => {
            let e = 10f32.powf(r.range(-2.0, 1.7));
            b([r.range(-4000.0, 4000.0), r.range(-50.0, 400.0), r.range(-4000.0, 4000.0)], [e * r.range(0.2, 1.0), e * r.range(0.2, 1.0), e * r.range(0.2, 1.0)])
        }
        _ => {
            let (cx, cz) = ((r.range(0.0, 4.0) as i32) as f32 * 100.0, (r.range(0.0, 4.0) as i32) as f32 * 100.0);
            b([cx + r.range(-20.0, 20.0), r.range(0.0, 30.0), cz + r.range(-20.0, 20.0)], [r.range(0.05, 6.0), r.range(0.05, 6.0), r.range(0.05, 6.0)])
        }
    }
}

fn diff(o: &mut Oracle, ours: &B2Tree) -> Result<(), String> {
    let theirs = o.dump()?;
    println!("  theirs {}\n  ours   root {} count {} cap {} proxies {} free {}", theirs[0], ours.root, ours.count, ours.nodes.len(), ours.proxies, ours.free);
    let mine: Vec<String> = ours.nodes.iter().enumerate().map(|(i, n)| line(i, n)).collect();
    let mut shown = 0;
    for (k, t) in theirs[1..].iter().enumerate() {
        if mine.get(k) != Some(t) && shown < 6 {
            shown += 1;
            println!("  theirs {t}\n  ours   {}", mine.get(k).map_or("-", String::as_str));
        }
    }
    Ok(())
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let oracle = required(argv, "--oracle")?;
    let so = flag(argv, "--so").unwrap_or_else(|| "/srv/agents/work/rust-builds/26139947/UnityPlayer.so".into());
    let num = |k: &str, d: u64| flag(argv, k).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (seeds, ops, base, every) = (num("--seeds", 40), num("--ops", 3000), num("--seed", 1), num("--every", 1).max(1));
    let mut child = Command::new(&oracle).arg(&so).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| format!("{oracle}: {e}"))?;
    let mut o = Oracle { stdin: child.stdin.take().ok_or("no stdin")?, stdout: BufReader::new(child.stdout.take().ok_or("no stdout")?) };
    let (mut bad, mut total) = (0, 0u64);
    for seed in base..base + seeds {
        let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mode = (seed % 4) as u32;
        let cap = (r.range(1.0, 80.0)) as i32;
        o.ask(&format!("bn {cap}"))?;
        let mut t = B2Tree::new(cap);
        let mut live: Vec<i32> = Vec::new();
        let mut last: Bounds = ([0.0; 3], [1.0; 3]);
        for k in 0..ops {
            let roll = r.next();
            let (what, ask) = if live.is_empty() || roll < 0.5 {
                let b = bounds(&mut r, mode, last);
                last = b;
                let p = t.create_proxy(b, k as i32);
                live.push(p);
                (format!("create {p}"), format!("bc {k} {} {}", hex(&b.0), hex(&b.1)))
            } else if roll < 0.7 {
                let p = live.swap_remove((r.next() * live.len() as f32) as usize % live.len());
                t.destroy_proxy(p);
                (format!("destroy {p}"), format!("bd {p}"))
            } else {
                let p = live[(r.next() * live.len() as f32) as usize % live.len()];
                let b = if r.next() < 0.2 { (t.nodes[p as usize].min, t.nodes[p as usize].max) } else { bounds(&mut r, mode, last) };
                t.move_proxy(p, b);
                (format!("move {p}"), format!("bm {p} {} {}", hex(&b.0), hex(&b.1)))
            };
            let answer = o.ask(&ask)?;
            total += 1;
            let ret_ok = !what.starts_with("create") || what.ends_with(&format!(" {answer}"));
            if ret_ok && (k % every != 0 && k + 1 != ops) {
                continue;
            }
            let theirs = o.ask("bh")?;
            if !ret_ok || theirs != format!("{:016x}", fnv(&t)) {
                bad += 1;
                println!("seed {seed} mode {mode} op {k} ({what}, native answered {answer}): trees differ");
                diff(&mut o, &t)?;
                break;
            }
        }
    }
    drop(o);
    let _ = child.wait();
    println!("{seeds} seeds, {total} ops: {bad} seeds differ");
    Ok(())
}
