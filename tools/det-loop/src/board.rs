//! `out/det/board/<sha>.tsv`: per scenario on one master, its frames, exact prefix and first
//! divergent stream, from the regress run's report.json `det` (tools/replay/src/det/judge.rs), then
//! the scoped prefixes: one per stream and the subject's (docs/net/replay/DET-LOOP.md § Board).

use std::path::Path;

use serde_json::Value;

use crate::cmd::s;

/// The streams with a prefix column each, in column order.
pub const STREAMS: [&str; 7] = ["takes", "parent", "position", "reparent", "kills", "draws", "sends"];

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
    /// report.json `det.subject` when it scoped one (DET.md § Subject).
    pub subject: Option<Subject>,
    /// The draws lag (`det.draws_gap`): net vanilla − ours draws, and the top key with its gap.
    pub lag: Option<(i64, String, i64)>,
}

/// The subject's prefixes; `None` frames mean that stream didn't diverge on the subject.
#[derive(Debug, Clone, PartialEq)]
pub struct Subject {
    pub ids: u64,
    /// The earliest of the subject's spawn streams (takes, parent, position, reparent, kills).
    pub prefix: u64,
    pub draws_proxy: Option<i64>,
    pub sends_conn: Option<i64>,
    pub state: u64,
    /// Ours' Random state already differs at the prefix frame: a shadow of the draws lag, not a lead.
    pub shadow: Option<bool>,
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

/// The existing columns first (cut -f stays valid), then the scoped prefixes.
pub const HEADER: &str = "scenario\tframes\tprefix\texact\tboot_takes\tboot_div_id\tstream\tframe\twhat\t\
p_takes\tp_parent\tp_position\tp_reparent\tp_kills\tp_draws\tp_sends\t\
subj_ids\tsubj_prefix\tsubj_shadow\tsubj_draws_proxy\tsubj_sends_conn\tsubj_state\tdraws_lag\tdraws_top";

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
        subject: subject(&d["subject"]),
        lag: lag(&d["draws_gap"]),
    })
}

fn subject(j: &Value) -> Option<Subject> {
    let frame = |v: &Value| v["frame"].as_i64();
    Some(Subject {
        ids: j["ids"].as_u64()?,
        prefix: j["prefix"].as_u64()?,
        draws_proxy: frame(&j["draws_proxy"]),
        sends_conn: frame(&j["sends_conn"]),
        state: j["state_diffs"].as_u64().unwrap_or(0),
        shadow: j["stream_shadow"].as_bool(),
    })
}

fn lag(g: &Value) -> Option<(i64, String, i64)> {
    Some((g["net"].as_i64()?, g["top"].as_str()?.replace(['\t', '\n'], " "), g["top_gap"].as_i64()?))
}

/// A stream's prefix: its first frame clamped to 0 (boot), or every frame when it never diverges.
fn prefix_of(frame: Option<i64>, frames: u64) -> String {
    frame.map_or(frames, |f| f.max(0) as u64).to_string()
}

pub fn line(r: &Row) -> String {
    let (takes, id) = r.boot.map_or((s("-"), s("-")), |(t, i)| (t.to_string(), i.to_string()));
    let per: Vec<String> = STREAMS.iter().map(|st| prefix_of(r.streams.iter().find(|t| t.0 == *st).map(|t| t.1), r.frames)).collect();
    let subj = r.subject.as_ref().map_or_else(
        || ["-"; 6].join("\t"),
        |j| {
            let shadow = j.shadow.map_or(s("-"), s);
            [j.ids.to_string(), j.prefix.to_string(), shadow, prefix_of(j.draws_proxy, r.frames), prefix_of(j.sends_conn, r.frames), j.state.to_string()].join("\t")
        },
    );
    let lag = r.lag.as_ref().map_or_else(|| s("-\t-"), |(net, k, g)| format!("{net}\t{k}:{g}"));
    format!("{}\t{}\t{}\t{}\t{takes}\t{id}\t{}\t{}\t{}\t{}\t{subj}\t{lag}", r.scenario, r.frames, r.prefix, r.exact, r.stream, r.frame, r.what, per.join("\t"))
}

pub fn write(path: &Path, rows: &[Row]) -> Result<(), String> {
    let mut s = String::from(HEADER);
    s.push('\n');
    rows.iter().for_each(|r| {
        s += &line(r);
        s.push('\n');
    });
    crate::cmd::write_atomic(path, &s)
}

/// The totals line: exact scenarios and the summed prefix (the north-star numbers per master), plus
/// the boot takes matched in scenarios still diverging at boot and the summed subject prefix.
pub fn totals(rows: &[Row]) -> String {
    let exact = rows.iter().filter(|r| r.exact).count();
    let (p, f): (u64, u64) = rows.iter().fold((0, 0), |a, r| (a.0 + r.prefix, a.1 + r.frames));
    let booting: Vec<u64> = rows.iter().filter_map(|r| r.boot.map(|b| b.0)).collect();
    let boot = if booting.is_empty() { String::new() } else { format!(", {} at boot ({} takes match)", booting.len(), booting.iter().sum::<u64>()) };
    let scoped: Vec<(u64, u64)> = rows.iter().filter_map(|r| r.subject.as_ref().map(|j| (j.prefix, r.frames))).collect();
    let subj = if scoped.is_empty() {
        String::new()
    } else {
        let (sp, sf) = scoped.iter().fold((0, 0), |a, x| (a.0 + x.0, a.1 + x.1));
        format!(", subject prefix {sp}/{sf} in {}", scoped.len())
    };
    format!("{exact}/{} exact, prefix {p}/{f} frames{boot}{subj}", rows.len())
}
