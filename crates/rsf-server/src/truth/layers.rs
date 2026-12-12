//! Truth `layers.json` (tools/truth LayerDump): Unity's layer collision matrix.

use std::path::{Path, PathBuf};

/// `[l]` has bit `m` set when layers `l` and `m` collide (`!Physics.GetIgnoreLayerCollision`).
pub type Matrix = [u32; 32];

/// `<truth>/layers.json`, or `RSF_LAYERS_JSON` (a staged dump).
pub fn path(truth: &Path) -> PathBuf {
    std::env::var_os("RSF_LAYERS_JSON").map_or_else(|| truth.join("layers.json"), Into::into)
}

pub fn load(truth: &Path) -> Result<Matrix, String> {
    let path = path(truth);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("{}: {e}; make it with `RSF_TRUTH_ONLY=layers SERVER_DIR=<install> tools/truth-run.sh` (docs/truth/TRUTH-EXTRACTOR.md)", path.display()))?;
    parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(text: &str) -> Result<Matrix, String> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let rows = v.get("collides").and_then(serde_json::Value::as_array).ok_or("no collides")?;
    if rows.len() != 32 {
        return Err(format!("{} collides rows, not 32", rows.len()));
    }
    let mut m = [0; 32];
    for (row, r) in m.iter_mut().zip(rows) {
        *row = r.as_u64().and_then(|x| u32::try_from(x).ok()).ok_or("collides row not a u32")?;
    }
    Ok(m)
}
