//! `force-check --oracle <physx_oracle> [--n N] [--seed S]`: random `Rigidbody.AddExplosionForce` calls
//! through `rigid::explosion_force` and UnityPlayer.so's own (tools/unity-native, `ef` lines); counts
//! answers whose force/torque bits differ.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use rsf_physics::{Quat, quat, v3};

use super::box_check::{Rng, hex, unit};
use super::{flag, required};

/// A body box near the origin, an explosion around it (a fifth inside), radius 0/1/2–8, upwards 0/2.5/any.
fn case(r: &mut Rng) -> String {
    let min = r.vec(-3.0, 0.0);
    let max = min + r.vec(0.2, 4.0);
    let pick = r.next();
    let pos = if pick < 0.2 { min + (max - min) * r.next() } else { r.vec(-8.0, 8.0) };
    let radius = [0.0, 1.0, r.range(2.0, 8.0)][(r.next() * 3.0) as usize % 3];
    let up = [0.0, 2.5, r.range(-3.0, 3.0)][(r.next() * 3.0) as usize % 3];
    let q: Quat = if r.next() < 0.2 { Quat::IDENTITY } else { let a = unit(r.vec(-1.0, 1.0)); quat(a.x * 0.6, a.y * 0.6, a.z * 0.6, 0.8) };
    let p = r.vec(-500.0, 500.0);
    // a fifth of the bodies put their COM on the lifted point: the (0, 1, 0) fallback
    let com = if pick < 0.04 { v3(0.0, 0.0, 0.0) } else { r.vec(-1.0, 1.0) };
    let force = r.range(3.0, 10000.0);
    format!(
        "ef {} 0 {}\n",
        hex(&[force, pos.x, pos.y, pos.z, radius, up]),
        hex(&[min.x, min.y, min.z, max.x, max.y, max.z, q.x, q.y, q.z, q.w, p.x, p.y, p.z, com.x, com.y, com.z])
    )
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let oracle = required(argv, "--oracle")?;
    let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x9e37_79b9_7f4a_7c15));
    let lines: Vec<String> = (0..n).map(|_| case(&mut rng)).collect();
    let mut child = Command::new(&oracle).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| format!("{oracle}: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let sent = lines.clone();
    let writer = std::thread::spawn(move || sent.iter().try_for_each(|l| stdin.write_all(l.as_bytes())));
    let answers: Vec<String> = BufReader::new(child.stdout.take().ok_or("no stdout")?).lines().map_while(Result::ok).collect();
    writer.join().map_err(|_| "writer panicked")?.map_err(|e| e.to_string())?;
    let (mut calls, mut bad) = (0, 0);
    for (line, answer) in lines.iter().zip(&answers) {
        let fields: Vec<&str> = line.split_whitespace().skip(1).collect();
        let theirs: Vec<&str> = answer.split_whitespace().take(7).collect();
        let ours = rsf_physics::rigid::oracle_ef_line(&fields);
        calls += usize::from(theirs.first() == Some(&"1"));
        if ours != theirs.join(" ") {
            if bad < 5 {
                eprintln!("{}\n  ours   {ours}\n  native {answer}", line.trim_end());
            }
            bad += 1;
        }
    }
    println!("force-check: {} cases ({calls} with a force call), {bad} differ", answers.len());
    if answers.len() != n || bad > 0 { Err(format!("{bad} differ, {} of {n} answered", answers.len())) } else { Ok(()) }
}
