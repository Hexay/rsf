//! `out/det/board/<sha>.tsv`: per scenario on one master, its frames, exact prefix and first
//! divergent stream, from the regress run's report.json `det` (tools/replay/src/det/judge.rs).

use std::path::Path;

use serde_json::Value;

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
}

pub const HEADER: &str = "scenario\tframes\tprefix\texact\tstream\tframe\twhat";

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
    })
}

pub fn line(r: &Row) -> String {
    format!("{}\t{}\t{}\t{}\t{}\t{}\t{}", r.scenario, r.frames, r.prefix, r.exact, r.stream, r.frame, r.what)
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

/// The totals line: exact scenarios and the summed prefix (the north-star numbers per master).
pub fn totals(rows: &[Row]) -> String {
    let exact = rows.iter().filter(|r| r.exact).count();
    let (p, f): (u64, u64) = rows.iter().fold((0, 0), |a, r| (a.0 + r.prefix, a.1 + r.frames));
    format!("{exact}/{} exact, prefix {p}/{f} frames", rows.len())
}
