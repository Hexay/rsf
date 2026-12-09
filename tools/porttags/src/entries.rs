//! Regress entries and their coverage, for `porttags select`.

use std::collections::BTreeSet;

pub const ENTRIES: &str = "data/regress";
const STORE: &str = "out/regress";

pub fn names() -> Result<Vec<String>, String> {
    let rd = std::fs::read_dir(ENTRIES).map_err(|e| format!("{ENTRIES}: {e}"))?;
    let mut out: Vec<String> = rd
        .filter_map(Result::ok)
        .filter_map(|d| d.file_name().to_str()?.strip_suffix(".toml").map(str::to_owned))
        .collect();
    out.sort();
    Ok(out)
}

pub fn canary(name: &str) -> bool {
    std::fs::read_to_string(format!("{ENTRIES}/{name}.toml"))
        .ok()
        .and_then(|s| s.parse::<toml::Table>().ok())
        .is_some_and(|t| t.get("rng_canary").and_then(toml::Value::as_bool) == Some(true))
}

/// The tags `<dir>/<name>/coverage.json` holds (dir: out/regress, the entry's newest plain replay, unless
/// `--coverage` names one side's run dirs); `None` without one.
pub fn coverage(name: &str, dir: Option<&str>) -> Option<Coverage> {
    let path = format!("{}/{name}/coverage.json", dir.unwrap_or(STORE));
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let hits = v["hits"].as_array()?.iter().filter_map(|h| h.as_str().map(str::to_owned)).collect();
    Some(Coverage { hits, io: v["io_instrumented"].as_u64().is_some_and(|n| n > 0), unity: v["unity_cover"].as_bool() == Some(true) })
}

pub struct Coverage {
    pub hits: BTreeSet<String>,
    /// It includes rsf-io's traced names.
    pub io: bool,
    /// It includes rsf-unity's `#[cover]` tags (older replays never recorded them).
    pub unity: bool,
}
