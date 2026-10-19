//! `data/fidelity-allow.toml`: known misses that do not fail the run, each with a reason.

use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Allow {
    /// A scene name or `*`.
    pub scene: String,
    /// A metric name as `metrics::judge` reports it (`de_p95`, `ssim`, ...).
    pub metric: String,
    pub reason: String,
}

#[derive(Deserialize, Debug, Default)]
#[serde(deny_unknown_fields)]
struct AllowFile {
    #[serde(default)]
    allow: Vec<Allow>,
}

pub fn parse(text: &str) -> Result<Vec<Allow>, String> {
    let f: AllowFile = toml::from_str(text).map_err(|e| e.to_string())?;
    if let Some(a) = f.allow.iter().find(|a| a.reason.trim().is_empty()) {
        return Err(format!(
            "allow {}/{}: every entry needs a reason",
            a.scene, a.metric
        ));
    }
    Ok(f.allow)
}

/// A missing file is an empty list.
pub fn load(path: &Path) -> Result<Vec<Allow>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => parse(&t).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The entry that allows `metric` failing in `scene`, if any.
pub fn find<'a>(list: &'a [Allow], scene: &str, metric: &str) -> Option<&'a Allow> {
    list.iter()
        .find(|a| (a.scene == "*" || a.scene == scene) && a.metric == metric)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_and_requires_reasons() -> Result<(), String> {
        let l = parse(
            "[[allow]]\nscene='*'\nmetric='ssim'\nreason='no grass'\n\
             [[allow]]\nscene='beach'\nmetric='de_p95'\nreason='no water shader'\n",
        )?;
        assert!(find(&l, "x", "ssim").is_some());
        assert!(find(&l, "beach", "de_p95").is_some() && find(&l, "x", "de_p95").is_none());
        assert!(parse("[[allow]]\nscene='*'\nmetric='ssim'\nreason=' '\n").is_err());
        let checked_in =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/fidelity-allow.toml");
        load(&checked_in)?;
        Ok(())
    }
}
