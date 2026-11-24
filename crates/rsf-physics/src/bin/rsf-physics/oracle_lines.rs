//! Driving tools/unity-native physx_oracle with text lines: send every line, compare each answer's first
//! `take` fields with ours.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use super::required;

/// Runs `--oracle` over `lines` (each "<tag> fields…\n"); `ours` answers a line's fields after the tag. Prints
/// `<name>: N cases, M differ` and returns the oracle's answers when none differ.
pub(crate) fn compare(argv: &[String], name: &str, lines: &[String], take: usize, ours: fn(&[&str]) -> String) -> Result<Vec<String>, String> {
    let oracle = required(argv, "--oracle")?;
    let mut child = Command::new(&oracle).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| format!("{oracle}: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let sent = lines.to_vec();
    let writer = std::thread::spawn(move || sent.iter().try_for_each(|l| stdin.write_all(l.as_bytes())));
    let answers: Vec<String> = BufReader::new(child.stdout.take().ok_or("no stdout")?).lines().map_while(Result::ok).collect();
    writer.join().map_err(|_| "writer panicked")?.map_err(|e| e.to_string())?;
    let mut bad = 0;
    for (line, answer) in lines.iter().zip(&answers) {
        let fields: Vec<&str> = line.split_whitespace().skip(1).collect();
        let theirs: Vec<&str> = answer.split_whitespace().take(take).collect();
        let mine = ours(&fields);
        if mine != theirs.join(" ") {
            if bad < 5 {
                eprintln!("{}\n  ours   {mine}\n  native {answer}", line.trim_end());
            }
            bad += 1;
        }
    }
    println!("{name}: {} cases, {bad} differ", answers.len());
    if answers.len() != lines.len() || bad > 0 { Err(format!("{bad} differ, {} of {} answered", answers.len(), lines.len())) } else { Ok(answers) }
}
