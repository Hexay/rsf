//! The reference frame as an `rdc export` look-alike (`passes.json` + `passes/<nnn>-<label>/
//! <slot>.exr`), so `fidelity passes <ref-dir> <shot-dir> --scene <name>` diffs rsf-game's pass
//! dump against it with `data/fidelity/passes.toml` unchanged. Targets are stored row 0 = scene
//! bottom (Unity's render-texture flip) and written top row first.

use crate::assets::Res;
use crate::scene::Target;
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
struct TargetInfo {
    slot: String,
    format: String,
    file: String,
}

#[derive(Serialize)]
struct Pass {
    index: usize,
    label: String,
    path: Vec<String>,
    last_eid: u64,
    targets: Vec<TargetInfo>,
}

#[derive(Serialize, Default)]
struct Export {
    source: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    present: Option<TargetInfo>,
    passes: Vec<Pass>,
}

#[derive(Default)]
pub struct Writer {
    ex: Export,
}

/// `t` with its rows reversed (bottom-first storage -> top-first image).
pub fn flipped(t: &Target) -> Vec<[f32; 4]> {
    let w = t.width as usize;
    t.pixels.chunks_exact(w).rev().flatten().copied().collect()
}

impl Writer {
    pub fn new() -> Self {
        Self {
            ex: Export {
                source: "shader-oracle reference",
                present: None,
                passes: Vec::new(),
            },
        }
    }

    /// The presented back buffer (`fidelity passes` target `present`): stored values.
    pub fn present(&mut self, dir: &Path, t: &Target) -> Res<()> {
        let file = "present.exr".to_string();
        fidelity::exr::write_rgba(&dir.join(&file), t.width, t.height, &flipped(t))?;
        self.ex.present = Some(TargetInfo {
            slot: "present".into(),
            format: "R8G8B8A8_UNORM_SRGB (stored values)".into(),
            file,
        });
        Ok(())
    }

    /// Adds a pass with `(slot, format note, target)` entries and writes their EXRs.
    pub fn pass(&mut self, dir: &Path, label: &str, targets: &[(&str, &str, &Target)]) -> Res<()> {
        let index = self.ex.passes.len();
        let sub = format!("passes/{index:03}-{}", label.replace([' ', '/', '+'], "_"));
        let mut infos = Vec::new();
        for (slot, format, t) in targets {
            let file = format!("{sub}/{slot}.exr");
            fidelity::exr::write_rgba(&dir.join(&file), t.width, t.height, &flipped(t))?;
            infos.push(TargetInfo {
                slot: slot.to_string(),
                format: format.to_string(),
                file,
            });
        }
        self.ex.passes.push(Pass {
            index,
            label: label.to_string(),
            path: vec![label.to_string()],
            last_eid: index as u64,
            targets: infos,
        });
        Ok(())
    }

    pub fn finish(&self, dir: &Path) -> Res<()> {
        std::fs::write(
            dir.join("passes.json"),
            serde_json::to_string_pretty(&self.ex)?,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flipping_reverses_rows() {
        let t = Target {
            width: 2,
            height: 2,
            pixels: vec![[0.0; 4], [1.0; 4], [2.0; 4], [3.0; 4]],
        };
        assert_eq!(flipped(&t), vec![[2.0; 4], [3.0; 4], [0.0; 4], [1.0; 4]]);
    }
}
