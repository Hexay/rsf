//! `replay probes`: one line per probe/trace record (PROBES.md § Record), in file order.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::Value;

use super::{Filter, list, resolve, show};
use crate::regress::flag;

pub fn run(p: &Path, flags: &[(String, String)], f: &Filter, out: &mut impl Write) -> Result<(), String> {
    let name = if flag(flags, "trace").is_some() { "trace.jsonl" } else { "probe.jsonl" };
    let path = resolve(p, name);
    let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let fns = list(flag(flags, "fn"));
    let user = flag(flags, "user").map(str::parse::<u64>).transpose().map_err(|e| format!("--user: {e}"))?;
    let (mut shown, mut matched) = (0usize, 0usize);
    for (n, line) in std::io::BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|e| format!("{}: {e}", path.display()))?;
        let Ok(r) = serde_json::from_str::<Value>(&line) else { continue };
        let name = r["fn"].as_str().unwrap_or_default();
        let t = r["t"].as_f64().unwrap_or(f64::NAN);
        if !(fns.is_empty() || fns.iter().any(|s| name.contains(s.as_str())))
            || !f.ent(r["ent"].as_u64())
            || user.is_some_and(|u| r["user"].as_u64() != Some(u))
            || !(f.t.0..=f.t.1).contains(&t)
        {
            continue;
        }
        matched += 1;
        if shown < f.max {
            shown += 1;
            writeln!(out, "{}", line_of(n + 1, &r, f)).map_err(|e| e.to_string())?;
        }
    }
    if matched > shown {
        writeln!(out, "… {} more", matched - shown).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `L<line> t=… seq=… fn ent= user= [pt=] [d=depth] k=v …`.
pub fn line_of(n: usize, r: &Value, f: &Filter) -> String {
    let mut s = format!("L{n} t={} seq={} {}", show(&r["t"], false), r["seq"], r["fn"].as_str().unwrap_or("?"));
    for k in ["ent", "user", "pt"] {
        if !r[k].is_null() {
            s += &format!(" {k}={}", show(&r[k], false));
        }
    }
    if r["depth"].as_u64().is_some_and(|d| d > 0) {
        s += &format!(" d={}", r["depth"]);
    }
    if r["capped"].as_bool() == Some(true) {
        s += " CAPPED";
    }
    if let Some(v) = r["v"].as_object() {
        for (k, x) in v.iter().filter(|(k, _)| f.field(k)) {
            s += &format!(" {k}={}", show(x, f.bits));
        }
    }
    if let Some(st) = r["stack"].as_array() {
        s += &format!(" stack=[{}]", st.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" < "));
    }
    s
}
