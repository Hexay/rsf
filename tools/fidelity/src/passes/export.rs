//! The vanilla side: `rdc export`'s passes.json (the fields used here) and the pass lookup.

use super::PassSpec;
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Deserialize)]
pub struct Export {
    #[serde(default)]
    present: Option<TargetInfo>,
    passes: Vec<ExportPass>,
}

#[derive(Debug, Deserialize)]
struct ExportPass {
    index: usize,
    label: String,
    path: Vec<String>,
    last_eid: u64,
    targets: Vec<TargetInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TargetInfo {
    #[serde(default)]
    slot: String,
    #[serde(default)]
    pub format: String,
    pub file: Option<String>,
}

impl Export {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join("passes.json");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The last exported pass matching the spec that has the wanted target saved:
    /// `(label, last event id, target)`.
    pub fn find(&self, spec: &PassSpec) -> Option<(String, u64, &TargetInfo)> {
        if spec.target == "present" {
            let t = self.present.as_ref().filter(|t| t.file.is_some())?;
            return Some(("present".into(), 0, t));
        }
        let hit = |p: &ExportPass| {
            spec.vanilla.iter().any(|s| {
                p.label.contains(s.as_str()) || p.path.iter().any(|x| x.contains(s.as_str()))
            })
        };
        self.passes
            .iter()
            .filter(|p| hit(p))
            .filter_map(|p| {
                let t = p
                    .targets
                    .iter()
                    .find(|t| t.slot == spec.target && t.file.is_some())?;
                Some((p, t))
            })
            .max_by_key(|(p, _)| p.index)
            .map(|(p, t)| (p.label.clone(), p.last_eid, t))
    }
}
