//! `fidelity statediff <a.json> <b.json>`: two graphics state files by name
//! (`fidelity::statediff`, docs/client/STATE-DUMP.md § Diff).

use super::Args;
use fidelity::state::StateFile;
use fidelity::statediff::{self, Tol, allow, report};
use std::path::{Path, PathBuf};

/// `out/state/<build>/<label>/<source>/<scene>.json` -> `out/state/<build>/<label>/diff/<scene>`.
fn default_out(b: &Path) -> PathBuf {
    let scene = b.file_stem().map_or_else(|| "diff".into(), |s| s.to_string_lossy().into_owned());
    let label = b.parent().and_then(Path::parent).unwrap_or(Path::new("."));
    label.join("diff").join(scene)
}

pub fn statediff(a: &Args) -> Result<u8, String> {
    a.only(&["allow", "tol", "out"])?;
    let (pa, pb) = (a.pos(0, "<a.json>")?, a.pos(1, "<b.json>")?);
    let (fa, fb) = (StateFile::read(Path::new(pa))?, StateFile::read(Path::new(pb))?);
    let tol = Tol::parse(a.or("tol", ""))?;
    let list = allow::load(Path::new(a.or("allow", "data/fidelity/state-allow.toml")))?;
    let mut r = statediff::diff(&fa, &fb, tol, (pa, pb));
    allow::apply(&mut r.findings, &list, &fb.scene);
    let out = a.get("out").map_or_else(|| default_out(Path::new(pb)), PathBuf::from);
    report::write(&out, &r)?;
    let counts: Vec<String> = report::counts(&r)
        .iter()
        .map(|(k, (open, allowed))| format!("{} {open}+{allowed}", k.label()))
        .collect();
    println!(
        "statediff {} vs {}: {} (open+allowed) -> {}",
        fa.source,
        fb.source,
        if counts.is_empty() { "identical".into() } else { counts.join(", ") },
        out.join("report.md").display()
    );
    Ok(r.exit_code())
}
