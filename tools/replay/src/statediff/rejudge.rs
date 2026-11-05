//! `replay statediff … --report <report.json>`: rewrites that replay report's `state` and its
//! `state:` triage rows from this binary's diff, so a report written by an older replay binary is
//! judged with the current differ and allow-list (`botfarm triage --vs`, BOTFARM-RUN.md § Comparing runs).

use std::path::Path;

use serde_json::Value;

use super::Report;
use crate::triage;

/// Set in the rewritten report: the state side was judged by a current binary.
pub const MARK: &str = "state_rejudged";

pub fn rewrite(path: &Path, r: &Report) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut json: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let rows = json["triage"].as_array().cloned().unwrap_or_default();
    let is_state = |c: &Value| c["cause"].as_str().is_some_and(|s| s.starts_with(triage::STATE));
    let old = rows.iter().find(|c| is_state(c));
    let w = &json["window"];
    // Keep the replay's own `until` and repro; a report without state rows falls back to its window.
    let until = old.and_then(|c| c["until"].as_f64()).unwrap_or_else(|| match (w["end"].as_f64(), w["origin"].as_f64()) {
        (Some(e), Some(o)) => triage::until(e, o),
        _ => 0.0,
    });
    let repro = old.or(rows.first()).and_then(|c| c["repro"].as_str()).unwrap_or_default().to_owned();
    let mut kept: Vec<Value> = rows.into_iter().filter(|c| !is_state(c)).collect();
    let new = serde_json::to_value(triage::state(&r.groups, until, &|_| repro.clone())).map_err(|e| e.to_string())?;
    kept.extend(new.as_array().cloned().unwrap_or_default());
    json["triage"] = Value::Array(kept);
    json["state"] = serde_json::to_value(r).map_err(|e| e.to_string())?;
    json[MARK] = Value::Bool(true);
    crate::write(path, &serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?)
}
