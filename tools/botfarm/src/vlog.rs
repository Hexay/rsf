//! Vanilla's `server.log` slice of a window (`vanilla.log`): the exceptions it logged, grouped,
//! minus web RCON's own (a socket the console client already closed).

use std::collections::BTreeMap;
use std::path::Path;

pub const FILE: &str = "vanilla.log";

/// Stack frames that mark an exception as RCON plumbing, not game code.
const NOISE: [&str; 2] = ["Facepunch.Rcon", "Fleck."];
/// Logging and framework frames, skipped when naming the game code an exception came from.
const LOGGING: [&str; 7] = ["UnityEngine.", "System.", "Network.", "BufferStream.", "(wrapper", "SilentOrbit.", "ProtoBuf."];

/// `Foo.BarException: message` (or a bare `…Exception`) at the start of a line.
fn is_head(l: &str) -> bool {
    !l.starts_with(char::is_whitespace)
        && l.split(':').next().is_some_and(|h| h.ends_with("Exception") && !h.contains(' '))
}

/// The first game frame below `head`: `  at A.B (…)` or `A:B(…)`.
fn origin<'a>(stack: &[&'a str]) -> &'a str {
    stack
        .iter()
        .map(|l| l.trim_start().trim_start_matches("at "))
        .find(|l| !l.is_empty() && !LOGGING.iter().any(|n| l.starts_with(n)))
        .map_or("?", |l| l.split(" [0x").next().unwrap_or(l))
}

/// `count× head — at frame`, most frequent first.
pub fn exceptions(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut by: BTreeMap<String, usize> = BTreeMap::new();
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| is_head(l)) {
        let stack: Vec<&str> = lines[i + 1..].iter().take_while(|s| !s.trim().is_empty() && !is_head(s)).copied().collect();
        if stack.iter().any(|s| NOISE.iter().any(|n| s.contains(n))) {
            continue;
        }
        let head: String = l.chars().take(160).collect();
        *by.entry(format!("{head} — at {}", origin(&stack))).or_default() += 1;
    }
    let mut out: Vec<(String, usize)> = by.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out.into_iter().map(|(k, n)| format!("{n}× {k}")).collect()
}

pub fn exceptions_in(dir: &Path) -> Vec<String> {
    exceptions(&std::fs::read_to_string(dir.join(FILE)).unwrap_or_default())
}
