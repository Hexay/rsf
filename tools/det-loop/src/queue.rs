//! `out/det/queue.tsv`: one row per divergent call (fn, kind, C# site) across scenarios, ranked by
//! scenarios blocked, then earliest frame. Rebuilt each pass from that master's findings, so a
//! fixed row drops out and the next one surfaces.

use std::collections::BTreeMap;
use std::path::Path;

/// One scenario's diagnosis on one master.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub scenario: String,
    /// Det frame of the divergence (calldiff's, else the board's first stream).
    pub frame: i64,
    pub fnn: String,
    pub kind: String,
    /// Vanilla's decompiled declaration (`out/decomp/…/T.cs:line`), `-` unknown.
    pub site: String,
    pub status: Status,
    /// The ready `task stepdiff …` line, when there is a vanilla record with `pre`.
    pub stepdiff: Option<String>,
    /// calldiff's report for this scenario.
    pub report: String,
    /// `-`, or past a boot divergence: `after-boot`, `after-boot:ids-only` (a boot shadow: only net
    /// ids differ) or `after-boot:call` (a real call difference).
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// `stepdiff` line ready.
    Ready,
    /// A boot divergence: the row's command is det-phases, not stepdiff.
    Boot,
    /// stepdiff ran: `same` (no statement differs on this vector), `differs`, or `unproven`
    /// (ours skipped: never read as clean).
    Stepped(String),
    /// A vanilla re-run with the fn armed as a vector probe is queued.
    NeedsVector,
    /// No wide-probe recording of the scenario yet: a re-run is queued.
    NeedsProbes,
    /// A call only ours makes: no vanilla record to replay.
    OursOnly,
    /// calldiff found no divergent call (the divergence is below the armed fns).
    NoCall,
}

impl Status {
    pub fn text(&self) -> String {
        match self {
            Self::Ready => "ready".into(),
            Self::Boot => "boot".into(),
            Self::Stepped(r) => format!("stepped:{r}"),
            Self::NeedsVector => "needs-vector".into(),
            Self::NeedsProbes => "needs-probes".into(),
            Self::OursOnly => "ours-only".into(),
            Self::NoCall => "no-call".into(),
        }
    }
}

pub struct Row {
    pub key: (String, String, String),
    pub scenarios: Vec<String>,
    pub frame: i64,
    /// The best finding's (status order: ready first).
    pub status: Status,
    pub stepdiff: Option<String>,
    pub report: String,
    pub note: String,
}

pub const HEADER: &str = "rank\tblocked\tframe\tfn\tkind\tsite\tstatus\tnote\tscenarios\tnext\treport";

/// Rows deduped by (fn, kind, site), ranked: most scenarios blocked, then earliest frame, then fn.
pub fn rank(found: &[Finding]) -> Vec<Row> {
    let mut by: BTreeMap<(String, String, String), Vec<&Finding>> = BTreeMap::new();
    for f in found {
        by.entry((f.fnn.clone(), f.kind.clone(), f.site.clone())).or_default().push(f);
    }
    let mut rows: Vec<Row> = by
        .into_iter()
        .map(|(key, mut fs)| {
            fs.sort_by(|a, b| a.status.cmp(&b.status).then(a.frame.cmp(&b.frame)));
            let mut scenarios: Vec<String> = fs.iter().map(|f| f.scenario.clone()).collect();
            scenarios.sort();
            scenarios.dedup();
            let best = fs[0];
            Row { key, frame: fs.iter().map(|f| f.frame).min().unwrap_or(-1), scenarios, status: best.status.clone(), stepdiff: best.stepdiff.clone(), report: best.report.clone(), note: best.note.clone() }
        })
        .collect();
    rows.sort_by(|a, b| b.scenarios.len().cmp(&a.scenarios.len()).then(a.frame.cmp(&b.frame)).then(a.key.cmp(&b.key)));
    rows
}

pub fn write(path: &Path, rows: &[Row]) -> Result<(), String> {
    let mut s = String::from(HEADER);
    s.push('\n');
    for (i, r) in rows.iter().enumerate() {
        let (f, k, site) = &r.key;
        s += &format!(
            "{}\t{}\t{}\t{f}\t{k}\t{site}\t{}\t{}\t{}\t{}\t{}\n",
            i + 1,
            r.scenarios.len(),
            r.frame,
            r.status.text(),
            r.note,
            r.scenarios.join(","),
            r.stepdiff.as_deref().unwrap_or("-"),
            r.report
        );
    }
    std::fs::write(path, s).map_err(|e| format!("{}: {e}", path.display()))
}
