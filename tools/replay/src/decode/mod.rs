//! `replay probes` / `replay watch`: probe.jsonl, trace.jsonl and watch.jsonl as readable lines —
//! hex-bit floats decoded, filtered by fn/ent/field/time. Streams the file. See
//! docs/net/PROBES.md § Reading records and docs/net/replay/STATEDIFF.md § Watch.

mod probes;
#[cfg(test)]
mod tests;
mod watch;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::Value;

use crate::regress::{flag, parse_flags};

pub fn main(sub: &str, args: &[String]) -> ExitCode {
    let res = parse_flags(args, &["bits", "trace", "all"]).and_then(|(pos, flags)| {
        let f = Filter::of(&flags)?;
        let [p] = pos.as_slice() else { return Err(usage(sub).into()) };
        let mut out = std::io::stdout().lock();
        if sub == "probes" { probes::run(Path::new(p), &flags, &f, &mut out) } else { watch::run(Path::new(p), &flags, &f, &mut out) }
    });
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{sub}: {e}");
            ExitCode::from(2)
        }
    }
}

fn usage(sub: &str) -> &'static str {
    if sub == "probes" {
        "usage: replay probes <probe.jsonl | trace.jsonl | dir> [--trace] [--fn S] [--ent N,…] [--user N] [--field P,…] [--t a-b] [--max N] [--bits]"
    } else {
        "usage: replay watch <watch.jsonl | dir> [--ent N,…] [--field P,…] [--static P,…] [--all] [--frames a-b] [--t a-b] [--max N] [--bits] [--schema F]"
    }
}

/// The record filters both subcommands share.
pub struct Filter {
    pub ents: Vec<u64>,
    /// Substrings of a field/leaf path; empty = all.
    pub fields: Vec<String>,
    pub t: (f64, f64),
    pub frames: (i64, i64),
    pub max: usize,
    pub bits: bool,
}

impl Filter {
    fn of(flags: &[(String, String)]) -> Result<Self, String> {
        let ents = list(flag(flags, "ent")).iter().map(|s| s.parse::<u64>().map_err(|e| format!("--ent {s}: {e}"))).collect::<Result<_, _>>()?;
        let max = flag(flags, "max").map_or(Ok(usize::MAX), str::parse).map_err(|e| format!("--max: {e}"))?;
        Ok(Self {
            ents,
            fields: list(flag(flags, "field")),
            t: range(flag(flags, "t"), f64::NEG_INFINITY, f64::INFINITY)?,
            frames: range(flag(flags, "frames"), i64::MIN, i64::MAX)?,
            max,
            bits: flag(flags, "bits").is_some(),
        })
    }

    pub fn ent(&self, id: Option<u64>) -> bool {
        self.ents.is_empty() || id.is_some_and(|i| self.ents.contains(&i))
    }

    pub fn field(&self, path: &str) -> bool {
        self.fields.is_empty() || self.fields.iter().any(|f| path.contains(f.as_str()))
    }
}

pub fn list(s: Option<&str>) -> Vec<String> {
    s.map(|s| s.split(',').filter(|x| !x.is_empty()).map(str::to_owned).collect()).unwrap_or_default()
}

/// `a-b`, either end optional (`a-`, `-b`); a lone number is `a-a`. Negative ends are not needed.
fn range<T: std::str::FromStr + Copy>(s: Option<&str>, lo: T, hi: T) -> Result<(T, T), String>
where
    T::Err: std::fmt::Display,
{
    let Some(s) = s else { return Ok((lo, hi)) };
    let p = |x: &str, d: T| if x.is_empty() { Ok(d) } else { x.parse::<T>().map_err(|e| format!("range {s}: {e}")) };
    match s.split_once('-') {
        Some((a, b)) => Ok((p(a, lo)?, p(b, hi)?)),
        None => p(s, lo).map(|v| (v, v)),
    }
}

/// A dir means its `name`.
pub fn resolve(p: &Path, name: &str) -> PathBuf {
    if p.is_dir() { p.join(name) } else { p.to_owned() }
}

/// A probe-format value with its hex-bit floats as numbers (`--bits`: `1.5(0x3fc00000)`).
pub fn show(v: &Value, bits: bool) -> String {
    match v {
        Value::String(s) => match hex_float(s) {
            Some(f) if bits => format!("{f}({s})"),
            Some(f) => f,
            None => format!("{s:?}"),
        },
        Value::Array(a) => format!("[{}]", a.iter().map(|x| show(x, bits)).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!("{{{}}}", m.iter().map(|(k, x)| format!("{k}: {}", show(x, bits))).collect::<Vec<_>>().join(", ")),
        v => v.to_string(),
    }
}

/// `"0x…"` of 8 hex digits as an f32, of 16 as an f64, printed shortest round-trip.
pub fn hex_float(s: &str) -> Option<String> {
    let h = s.strip_prefix("0x")?;
    match h.len() {
        8 => u32::from_str_radix(h, 16).ok().map(|b| format!("{:?}", f32::from_bits(b))),
        16 => u64::from_str_radix(h, 16).ok().map(|b| format!("{:?}", f64::from_bits(b))),
        _ => None,
    }
}
