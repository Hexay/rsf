//! `replay actions <report.json | replay out dir> [--action N|A-B] [--all] [--conn C]`: each
//! action's server messages on both sides, merged by time (seconds after the action), from the
//! report's `vanilla_sent` / `ours_sent`. Default: differing actions only. A send past the action's
//! window (the next action, or `align::WINDOW`) is marked `>`: it counts for no action there.
//! docs/net/replay/STREAMS.md § Actions.

use serde_json::Value;

use crate::align::WINDOW;

pub fn main(args: &[String]) -> std::process::ExitCode {
    match run(args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("replay actions: {e}");
            std::process::ExitCode::from(2)
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let mut path = None;
    let (mut range, mut all, mut conn) = ((1, usize::MAX), false, None::<String>);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--all" => all = true,
            "--action" => range = parse_range(it.next().ok_or("--action N|A-B")?)?,
            "--conn" => conn = Some(it.next().ok_or("--conn C")?.clone()),
            p => path = Some(p.to_owned()),
        }
    }
    let mut path = std::path::PathBuf::from(path.ok_or("usage: replay actions <report.json | dir> [--action N|A-B] [--all] [--conn C]")?);
    if path.is_dir() {
        path.push("report.json");
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let root: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    for (name, life) in lives(&root) {
        if conn.as_ref().is_some_and(|c| *c != name) {
            continue;
        }
        let acts = life["actions"].as_array().cloned().unwrap_or_default();
        for (i, a) in acts.iter().enumerate() {
            let n = a["n"].as_u64().unwrap_or(0) as usize;
            let differs = !list(&a["missing"]).is_empty() || !list(&a["extra"]).is_empty();
            if n < range.0 || n > range.1 || !(all || differs || range.0 == range.1) {
                continue;
            }
            print_action(&name, a, acts.get(i + 1));
        }
    }
    Ok(())
}

fn parse_range(s: &str) -> Result<(usize, usize), String> {
    let num = |x: &str| x.parse::<usize>().map_err(|e| format!("--action {s}: {e}"));
    match s.split_once('-') {
        Some((a, b)) => Ok((num(a)?, num(b)?)),
        None => num(s).map(|n| (n, n)),
    }
}

/// (connection, life report): a multi report's connections, else the report's lives, else itself.
fn lives(root: &Value) -> Vec<(String, Value)> {
    if let Some(c) = root["connections"].as_array() {
        return c.iter().map(|c| (c["conn"].to_string(), c["report"].clone())).collect();
    }
    match root["lives"].as_array() {
        Some(l) => l.iter().map(|l| (format!("life{}", l["life"]), l.clone())).collect(),
        None => vec![("-".into(), root.clone())],
    }
}

fn list(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

fn sent(v: &Value) -> Vec<(f64, String)> {
    let row = |r: &Value| Some((r.get(0)?.as_f64()?, r.get(1)?.as_str()?.to_owned()));
    v.as_array().map(|a| a.iter().filter_map(row).collect()).unwrap_or_default()
}

fn print_action(conn: &str, a: &Value, next: Option<&Value>) {
    let t = |v: &Value, k: &str| v[k].as_f64().unwrap_or(f64::NAN);
    let (vt, ot) = (t(a, "vanilla_t"), t(a, "ours_t"));
    let span = |k: &str, at: f64| next.map_or(WINDOW, |n| (t(n, k) - at).min(WINDOW));
    let (vend, oend) = (span("vanilla_t", vt), span("ours_t", ot));
    println!(
        "#{} {} conn {conn} target {} vanilla {vt:.3} (window {vend:.3}) ours {ot:.3} (window {oend:.3}) missing {:?} extra {:?}",
        a["n"], a["label"].as_str().unwrap_or("?"), a["target"], list(&a["missing"]), list(&a["extra"])
    );
    let mut rows: Vec<(f64, char, String)> = sent(&a["vanilla_sent"]).into_iter().map(|(t, k)| (t, 'v', k)).collect();
    rows.extend(sent(&a["ours_sent"]).into_iter().map(|(t, k)| (t, 'o', k)));
    rows.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    for (t, side, key) in rows {
        let past = t >= if side == 'v' { vend } else { oend };
        println!("  {side} {}{t:+.4} {key}", if past { '>' } else { ' ' });
    }
}
