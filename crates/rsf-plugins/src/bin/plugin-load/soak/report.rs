//! Groups a soak's plugin errors by cause: Oxide's log (hook, timer and command failures, other
//! error lines, slow calls), the server log (host warnings and errors, plugins' Unity log
//! errors, panics) and the host's report (stand-in members hit).

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;

#[derive(Serialize, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    /// hook | timer | command | error | slow | unity | host | panic
    pub kind: &'static str,
    pub plugin: String,
    /// The hook, timer delay, command or log target.
    pub site: String,
    pub error: String,
    /// First stack frame outside the runtime and Oxide.Core.
    pub frame: String,
}

#[derive(Serialize)]
pub struct Group {
    #[serde(flatten)]
    pub key: Key,
    pub count: u32,
}

#[derive(Serialize, Default)]
pub struct Report {
    pub groups: Vec<Group>,
    pub totals: BTreeMap<&'static str, u32>,
    pub hits: Vec<String>,
}

impl Report {
    pub fn collect(root: &Path, server_log: &Path) -> Report {
        let mut keys: Vec<Key> = Vec::new();
        let mut logs: Vec<_> = std::fs::read_dir(root.join("logs"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("oxide_")))
            .collect();
        logs.sort();
        for l in logs {
            keys.extend(oxide_entries(&std::fs::read_to_string(l).unwrap_or_default()));
        }
        keys.extend(server_entries(&std::fs::read_to_string(server_log).unwrap_or_default()));
        let mut counts: BTreeMap<Key, u32> = BTreeMap::new();
        for k in keys {
            *counts.entry(k).or_default() += 1;
        }
        let mut r = Report { hits: hits(root), ..Report::default() };
        for (k, n) in &counts {
            *r.totals.entry(k.kind).or_default() += n;
        }
        r.groups = counts.into_iter().map(|(key, count)| Group { key, count }).collect();
        r.groups.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
        r
    }

    /// Errors only: slow calls are listed but not counted as errors.
    pub fn errors(&self) -> u32 {
        self.totals.iter().filter(|(k, _)| **k != "slow").map(|(_, n)| n).sum()
    }
}

fn hits(root: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(root.join("logs/rsf-report.json")).unwrap_or_default();
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v.get("hits").cloned())
        .and_then(|h| serde_json::from_value(h).ok())
        .unwrap_or_default()
}

/// `HH:MM [Level] message` + continuation lines (stack traces).
fn oxide_entries(text: &str) -> Vec<Key> {
    let mut out = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((level, msg)) = header(line) else { continue };
        let mut stack = Vec::new();
        while let Some(next) = lines.peek() {
            if header(next).is_some() {
                break;
            }
            stack.push(lines.next().unwrap_or_default());
        }
        let key = match level {
            "Error" => error_key(msg, &stack),
            "Warning" => slow_key(msg),
            _ => None,
        };
        out.extend(key);
    }
    out
}

fn header(line: &str) -> Option<(&str, &str)> {
    let b = line.as_bytes();
    let clock = b.len() > 7 && b[2] == b':' && b[5] == b' ' && b[6] == b'[' && b[..2].iter().chain(&b[3..5]).all(u8::is_ascii_digit);
    if !clock {
        return None;
    }
    let (level, msg) = line[7..].split_once("] ")?;
    Some((level, msg))
}

fn error_key(msg: &str, stack: &[&str]) -> Option<Key> {
    let frame = frame(stack);
    if let Some(rest) = msg.strip_prefix("Failed to call hook '") {
        let (hook, rest) = rest.split_once("' on plugin '")?;
        let (plugin, ex) = rest.split_once("' (")?;
        return Some(key("hook", plugin, hook, ex, frame));
    }
    if let Some(rest) = msg.strip_prefix("Failed to run a ") {
        let (delay, rest) = rest.split_once(" timer")?;
        let (plugin, ex) = rest.strip_prefix(" in '").and_then(|r| r.split_once("' (")).unwrap_or(("?", rest));
        return Some(key("timer", plugin, delay, ex, frame));
    }
    if let Some(rest) = msg.strip_prefix("Failed to run command '") {
        let (cmd, rest) = rest.split_once("' on plugin '")?;
        let (plugin, ex) = rest.split_once("'. (")?;
        return Some(key("command", plugin, cmd, ex, frame));
    }
    let (plugin, text) = match msg.strip_prefix('[').and_then(|r| r.split_once("] ")) {
        Some((p, t)) => (p, t),
        None => ("", msg),
    };
    Some(key("error", plugin, "", text, frame))
}

/// Oxide's "Calling 'Hook' on 'Plugin vX' took Nms" (the averages are skipped).
fn slow_key(msg: &str) -> Option<Key> {
    let rest = msg.strip_prefix("Calling '")?;
    if msg.contains("took average") {
        return None;
    }
    let (hook, rest) = rest.split_once("' on '")?;
    let (plugin, _) = rest.split_once("' took")?;
    Some(key("slow", plugin, hook, "", String::new()))
}

fn key(kind: &'static str, plugin: &str, site: &str, error: &str, frame: String) -> Key {
    let plugin = plugin.rsplit_once(" v").map_or(plugin, |(p, _)| p).to_owned();
    let error = normalize(error.trim_end_matches(')'));
    Key { kind, plugin, site: site.to_owned(), error, frame }
}

/// Digit runs become `N` (ids, positions), so one cause is one group.
fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut digits = false;
    for c in s.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('N');
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out.chars().take(200).collect()
}

fn frame(stack: &[&str]) -> String {
    stack
        .iter()
        .filter_map(|l| l.trim().strip_prefix("at "))
        .map(|f| f.split_once('(').map_or(f, |(m, _)| m))
        .find(|m| !m.starts_with("System.") && !m.starts_with("Oxide.Core.") && !m.starts_with("Rsf.Standin.NotImpl"))
        .unwrap_or_default()
        .to_owned()
}

/// Host warnings and errors (`rsf_server::plugins*`, `rsf_plugins*` other than Oxide's own log
/// lines), plugins' Unity log warnings/errors, panics.
fn server_entries(text: &str) -> Vec<Key> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = strip_ansi(raw);
        if line.contains("panicked at") {
            out.push(key("panic", "", "", line.split_once("panicked at").map_or("", |(_, r)| r), String::new()));
            continue;
        }
        let Some((level, rest)) = ["WARN", "ERROR"].iter().find_map(|l| line.split_once(&format!(" {l} ")).map(|(_, r)| (*l, r))) else {
            continue;
        };
        let Some((target, msg)) = rest.trim_start().split_once(": ") else { continue };
        if !target.contains("plugins") {
            continue;
        }
        match msg.strip_prefix("[plugins] ") {
            Some(m) if header(m).is_some() => {}
            Some(m) => {
                let (plugin, text) = m.strip_prefix('[').and_then(|r| r.split_once("] ")).unwrap_or(("", m));
                out.push(key("unity", plugin, level, text, String::new()));
            }
            None => out.push(key("host", "", target, msg, String::new())),
        }
    }
    out
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut esc = false;
    for c in s.chars() {
        match (esc, c) {
            (false, '\x1b') => esc = true,
            (true, 'm') => esc = false,
            (true, _) => {}
            (false, c) => out.push(c),
        }
    }
    out
}

pub fn markdown(r: &Report, header: &str) -> String {
    let mut md = format!("{header}\n\n");
    let totals: Vec<String> = r.totals.iter().map(|(k, n)| format!("{k} {n}")).collect();
    md += &format!("Errors: {} ({}); stand-in members hit: {}.\n\n", r.errors(), totals.join(", "), r.hits.len());
    md += "| count | kind | plugin | site | error | frame |\n|---|---|---|---|---|---|\n";
    for g in &r.groups {
        let k = &g.key;
        let cell = |s: &str| s.replace('|', "\\|");
        md += &format!("| {} | {} | {} | {} | {} | {} |\n", g.count, k.kind, cell(&k.plugin), cell(&k.site), cell(&k.error), cell(&k.frame));
    }
    if !r.hits.is_empty() {
        md += "\n## Stand-in members hit\n\n";
        for h in &r.hits {
            md += &format!("- `{h}`\n");
        }
    }
    md
}
