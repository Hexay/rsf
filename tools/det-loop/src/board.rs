//! `out/det/board/<sha>.tsv`: per scenario on one master, its frames, exact prefix and first
//! divergent stream, from the regress run's report.json `det` (tools/replay/src/det/judge.rs).

use std::path::Path;

use serde_json::Value;

use crate::cmd::s;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub scenario: String,
    pub frames: u64,
    pub prefix: u64,
    pub exact: bool,
    /// The earliest stream's name, frame and text (`-`, -1, `` when exact).
    pub stream: String,
    pub frame: i64,
    pub what: String,
    /// While boot diverges (prefix 0): boot takes matched and the first divergent take's id, so boot
    /// work shows as movement. `None` once boot takes all match.
    pub boot: Option<(u64, u64)>,
    /// Every stream's first (stream, frame, text), earliest first: the later ones are the targets
    /// while boot diverges.
    pub streams: Vec<(String, i64, String)>,
    /// A target derived from a boot-blocked row's first stream at frame ≥ 1 ([`targets`]).
    pub after_boot: bool,
}

/// Boot-time: vanilla's frame -1 (boot) and 0 (ours' boot frame, the connects).
pub fn boot_time(frame: i64) -> bool {
    frame <= 0
}

/// What to diagnose for a non-exact row: itself, or while boot diverges each boot-time stream
/// (`boot` rows) and the earliest stream past boot, marked `after_boot`.
pub fn targets(r: &Row) -> Vec<Row> {
    if !boot_time(r.frame) {
        return vec![r.clone()];
    }
    let as_target = |(stream, frame, what): &(String, i64, String), after_boot| Row { stream: stream.clone(), frame: *frame, what: what.clone(), after_boot, ..r.clone() };
    let mut out: Vec<Row> = r.streams.iter().filter(|t| boot_time(t.1)).map(|t| as_target(t, false)).collect();
    if out.is_empty() {
        out.push(r.clone());
    }
    out.extend(r.streams.iter().find(|t| !boot_time(t.1)).map(|t| as_target(t, true)));
    out
}

pub const HEADER: &str = "scenario\tframes\tprefix\texact\tboot_takes\tboot_div_id\tstream\tframe\twhat";

/// The row of a run dir's report.json; `None` when it has no `det` (not a det run, or it failed).
pub fn row(scenario: &str, report: &Value) -> Option<Row> {
    let d = report.get("det")?;
    let first = &d["first"];
    Some(Row {
        scenario: scenario.to_owned(),
        frames: d["frames"].as_u64()?,
        prefix: d["prefix"].as_u64()?,
        exact: d["exact"].as_bool().unwrap_or(false),
        stream: first["stream"].as_str().unwrap_or("-").to_owned(),
        frame: first["frame"].as_i64().unwrap_or(-1),
        what: first["what"].as_str().unwrap_or("").replace(['\t', '\n'], " "),
        boot: d["boot_div_id"].as_u64().map(|id| (d["boot_takes"].as_u64().unwrap_or(0), id)),
        streams: d["streams"].as_array().map_or_else(Vec::new, |a| {
            a.iter().filter_map(|t| Some((t["stream"].as_str()?.to_owned(), t["frame"].as_i64()?, t["what"].as_str().unwrap_or("").replace(['\t', '\n'], " ")))).collect()
        }),
        after_boot: false,
    })
}

pub fn line(r: &Row) -> String {
    let (takes, id) = r.boot.map_or((s("-"), s("-")), |(t, i)| (t.to_string(), i.to_string()));
    format!("{}\t{}\t{}\t{}\t{takes}\t{id}\t{}\t{}\t{}", r.scenario, r.frames, r.prefix, r.exact, r.stream, r.frame, r.what)
}

pub fn write(path: &Path, rows: &[Row]) -> Result<(), String> {
    let mut s = String::from(HEADER);
    s.push('\n');
    rows.iter().for_each(|r| {
        s += &line(r);
        s.push('\n');
    });
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(path, s).map_err(|e| format!("{}: {e}", path.display()))
}

/// The totals line: exact scenarios and the summed prefix (the north-star numbers per master), plus
/// the boot takes matched in scenarios still diverging at boot.
pub fn totals(rows: &[Row]) -> String {
    let exact = rows.iter().filter(|r| r.exact).count();
    let (p, f): (u64, u64) = rows.iter().fold((0, 0), |a, r| (a.0 + r.prefix, a.1 + r.frames));
    let booting: Vec<u64> = rows.iter().filter_map(|r| r.boot.map(|b| b.0)).collect();
    let boot = if booting.is_empty() { String::new() } else { format!(", {} at boot ({} takes match)", booting.len(), booting.iter().sum::<u64>()) };
    format!("{exact}/{} exact, prefix {p}/{f} frames{boot}", rows.len())
}
