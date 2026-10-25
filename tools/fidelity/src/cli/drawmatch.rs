//! `fidelity drawmatch <export>/<scene> <ours-dump>`: pairs vanilla and our draws and reports the
//! divergences (`crate::passes::drawmatch`).

use super::Args;
use fidelity::passes::drawmatch;
use std::path::{Path, PathBuf};

/// runtime.json sits at the capture run root; the export scene dir is `<run>/export/<scene>`.
fn find_runtime(export_scene: &Path, flag: Option<&str>) -> Result<PathBuf, String> {
    if let Some(p) = flag {
        return Ok(PathBuf::from(p));
    }
    let mut dir = export_scene.to_path_buf();
    for _ in 0..3 {
        if let Some(p) = dir.parent() {
            dir = p.to_path_buf();
            let rt = dir.join("runtime.json");
            if rt.is_file() {
                return Ok(rt);
            }
        }
    }
    Err("runtime.json not found above the export scene dir; pass --runtime <file>".into())
}

pub fn drawmatch(a: &Args) -> Result<u8, String> {
    a.only(&["runtime", "out"])?;
    let export_scene = PathBuf::from(a.pos(0, "<export>/<scene> directory (actions.json)")?);
    let dump = Path::new(a.pos(1, "rsf-game --dump-passes dir (drawlist.json / ours-info.json)")?);
    let runtime = find_runtime(&export_scene, a.get("runtime"))?;
    let out = a
        .get("out")
        .map_or_else(|| export_scene.join("drawmatch"), PathBuf::from);
    let report = drawmatch::run(&export_scene, &runtime, dump)?;
    let path = drawmatch::write(&out, &report)?;
    println!(
        "drawmatch {}: {} mode, {} vanilla / {} ours draws -> {}",
        report.scene,
        report.mode,
        report.van.len(),
        report.ours.len(),
        path
    );
    Ok(0)
}
