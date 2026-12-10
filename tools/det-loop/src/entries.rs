//! The det scenarios: `data/regress/det-*.toml` (`replay regress pin-det`), each with its store
//! `out/regress/<name>/` (scenario.txt, det-input.bin, the boot save and map).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub frames: u32,
    pub map: String,
    /// The recording's bots (owners): holders for a probe re-run.
    pub bots: usize,
    /// The vanilla recording's identity (det.jsonl's checksum): probe re-runs are cached per it.
    pub rec: String,
}

#[derive(Deserialize)]
struct Toml {
    replay: Replay,
    #[serde(default)]
    files: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Replay {
    map: String,
    #[serde(default)]
    moderators: Vec<u64>,
    det: Option<Det>,
}

#[derive(Deserialize)]
struct Det {
    frames: u32,
}

impl Entry {
    pub fn store(&self) -> PathBuf {
        PathBuf::from("out/regress").join(&self.name)
    }
}

/// Every det entry (a `[replay.det]` table), by name; `only` narrows them.
pub fn load(only: &[String]) -> Result<Vec<Entry>, String> {
    let dir = Path::new("data/regress");
    let rd = std::fs::read_dir(dir).map_err(|e| format!("{}: {e} (run from a checkout root)", dir.display()))?;
    let mut out = Vec::new();
    for p in rd.flatten().map(|e| e.path()) {
        let Some(name) = p.file_stem().and_then(|s| s.to_str()).filter(|n| n.starts_with("det-")) else { continue };
        if !only.is_empty() && !only.iter().any(|o| o == name) {
            continue;
        }
        let s = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let t: Toml = toml::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))?;
        let Some(det) = t.replay.det else { continue };
        let rec = t.files.get("det.jsonl").map_or("unknown".into(), |h| h.chars().take(12).collect());
        out.push(Entry { name: name.to_owned(), frames: det.frames, map: t.replay.map, bots: t.replay.moderators.len(), rec });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    if !only.is_empty() && out.len() != only.len() {
        let have: Vec<&str> = out.iter().map(|e| e.name.as_str()).collect();
        let miss: Vec<&String> = only.iter().filter(|o| !have.contains(&o.as_str())).collect();
        return Err(format!("not det entries: {miss:?}"));
    }
    Ok(out)
}
