//! The vanilla side: `rdc export`'s passes.json (the fields used here), the shaders
//! `shader-oracle runtime` identified in each pass, and the pass lookup.

use super::PassSpec;
use super::decode::Img;
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Deserialize)]
pub struct Export {
    /// "D3D11" on the real client; absent in `shader-oracle reference` exports.
    #[serde(default)]
    api: Option<String>,
    #[serde(default)]
    present: Option<TargetInfo>,
    #[serde(default)]
    main_size: Option<[u32; 2]>,
    passes: Vec<ExportPass>,
}

#[derive(Debug, Deserialize)]
struct ExportPass {
    index: usize,
    label: String,
    path: Vec<String>,
    /// RenderDoc event range; absent in `shader-oracle reference` exports.
    #[serde(default)]
    first_eid: u64,
    #[serde(default)]
    last_eid: u64,
    targets: Vec<TargetInfo>,
    /// "<shader> p<pass>" of every identified draw in the pass (runtime.json).
    #[serde(skip)]
    shaders: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TargetInfo {
    #[serde(default)]
    slot: String,
    #[serde(default)]
    resource: u64,
    #[serde(default)]
    swap: bool,
    #[serde(default)]
    pub format: String,
    /// The typed view a TYPELESS target was saved through (newer exports only).
    #[serde(default)]
    view_format: Option<String>,
    pub file: Option<String>,
    /// 0 = unknown (reference exports).
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
}

fn f16_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let man = f32::from(h & 0x3ff);
    sign * match exp {
        0 => man * (-24f32).exp2(),
        31 if man == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        e => (1.0 + man / 1024.0) * ((e - 15) as f32).exp2(),
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[derive(Deserialize)]
struct RuntimeDraw {
    scene: String,
    eid: u64,
    shader: String,
    pass: usize,
}

impl Export {
    /// `dir` = `<run>/export/<scene>`; the shader names come from `<run>/runtime.json` when it
    /// exists (the real client's release build emits no debug markers, so passes are found by
    /// what they draw).
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join("passes.json");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut ex: Self =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let scene = dir.file_name().map(|n| n.to_string_lossy().into_owned());
        let runtime = dir.join("../../runtime.json");
        if let (Some(scene), Ok(text)) = (scene, std::fs::read_to_string(&runtime)) {
            let draws: Vec<RuntimeDraw> =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", runtime.display()))?;
            for d in draws.iter().filter(|d| d.scene == scene) {
                if let Some(p) = ex
                    .passes
                    .iter_mut()
                    .find(|p| (p.first_eid..=p.last_eid).contains(&d.eid))
                {
                    p.shaders.push(format!("{} p{}", d.shader, d.pass));
                }
            }
        }
        Ok(ex)
    }

    /// A found target as the pass left it, top row first and linear. Unity renders cameras into
    /// textures Y-flipped on D3D (row 0 = scene bottom; the back buffer is upright). Exports
    /// without `view_format` saved TYPELESS targets as UNORM: RRP's R16G16B16A16 targets are
    /// SFloat (the half bits are recovered from the UNORM value; the EXR's half storage leaves
    /// ~0.4 % error), and `srgb` re-applies the SRGB view of the 8-bit G-buffer targets.
    /// Reference exports are written upright and typed already.
    pub fn load_target(&self, dir: &Path, t: &TargetInfo, srgb: bool) -> Result<Img, String> {
        let mut img = Img::load(&dir.join(t.file.as_deref().unwrap_or_default()))?;
        if self.api.as_deref() == Some("D3D11") && !t.swap {
            let rows: Vec<_> = img.px.chunks(img.w).rev().flatten().copied().collect();
            img.px = rows;
        }
        if t.view_format.is_some() {
            return Ok(img);
        }
        match t.format.as_str() {
            "R16G16B16A16_TYPELESS" => {
                for c in img.px.iter_mut().flatten() {
                    let bits = (*c * 65535.0).round().clamp(0.0, 65535.0) as u16;
                    *c = f16_to_f32(bits);
                }
            }
            "R8G8B8A8_TYPELESS" if srgb => {
                for p in &mut img.px {
                    for c in &mut p[..3] {
                        *c = srgb_to_linear(*c);
                    }
                }
            }
            _ => {}
        }
        Ok(img)
    }

    fn hit(p: &ExportPass, keys: &[String]) -> bool {
        keys.iter().any(|s| {
            s == "*"
                || p.label.contains(s.as_str())
                || p.path.iter().any(|x| x.contains(s.as_str()))
                // Prefix, so "Rust/X" never matches "Hidden/ReflectionProbeEx/Rust/X".
                || p.shaders.iter().any(|x| x.starts_with(s.as_str()))
        })
    }

    fn label(p: &ExportPass) -> String {
        match p.shaders.first() {
            Some(s) => format!("#{} {s}", p.index),
            None => format!("#{} {}", p.index, p.label),
        }
    }

    fn size_ok(&self, spec: &PassSpec, t: &TargetInfo) -> bool {
        spec.vanilla_any_size
            || t.width == 0
            || self.main_size.is_none_or(|m| m == [t.width, t.height])
    }

    /// The last exported pass matching the spec that has the wanted target saved:
    /// `(label, last event id, target)`. `vanilla_before` bounds the search to passes before the
    /// first one matching any of its keys (unbounded when none does); `vanilla_resource_of`
    /// requires the target resource another spec found (one level); targets off the main size
    /// count only with `vanilla_any_size`.
    pub fn find(&self, spec: &PassSpec, all: &[PassSpec]) -> Option<(String, u64, &TargetInfo)> {
        if spec.target == "present" {
            let t = self.present.as_ref().filter(|t| t.file.is_some())?;
            return Some(("present".into(), 0, t));
        }
        let bound = self
            .passes
            .iter()
            .find(|p| Self::hit(p, &spec.vanilla_before))
            .map_or(usize::MAX, |p| p.index);
        let resource = match &spec.vanilla_resource_of {
            Some(name) => {
                let other = all.iter().find(|s| &s.name == name)?;
                Some(self.find(other, &[])?.2.resource)
            }
            None => None,
        };
        self.passes
            .iter()
            .filter(|p| p.index < bound && Self::hit(p, &spec.vanilla))
            .filter_map(|p| {
                let t = p.targets.iter().find(|t| {
                    t.slot == spec.target
                        && t.file.is_some()
                        && self.size_ok(spec, t)
                        && resource.is_none_or(|r| r == t.resource)
                })?;
                Some((p, t))
            })
            .max_by_key(|(p, _)| p.index)
            .map(|(p, t)| (Self::label(p), p.last_eid, t))
    }
}

#[cfg(test)]
mod tests {
    use super::{Export, PassSpec, f16_to_f32};

    #[test]
    fn smaller_targets_need_any_size() -> Result<(), String> {
        let target = |w, file: &str| {
            format!(
                r#"{{"slot":"rt0","width":{w},"height":{w},"format":"R16G16B16A16_FLOAT","file":"{file}"}}"#
            )
        };
        let json = format!(
            r#"{{"main_size":[64,64],"passes":[
              {{"index":0,"label":"X","path":[],"targets":[{}]}},
              {{"index":1,"label":"X","path":[],"targets":[{}]}}]}}"#,
            target(64, "main.exr"),
            target(32, "half.exr")
        );
        let ex: Export = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let spec = |any: bool| -> Result<PassSpec, String> {
            toml::from_str(&format!(
                "name = \"p\"\nvanilla = [\"X\"]\ntarget = \"rt0\"\ndecode = \"hdr\"\nvanilla_any_size = {any}"
            ))
            .map_err(|e| e.to_string())
        };
        let (main, any) = (spec(false)?, spec(true)?);
        assert_eq!(
            ex.find(&main, &[]).map(|(l, _, _)| l).as_deref(),
            Some("#0 X")
        );
        assert_eq!(
            ex.find(&any, &[]).map(|(l, _, _)| l).as_deref(),
            Some("#1 X")
        );
        Ok(())
    }

    #[test]
    fn half_bits() {
        for (bits, v) in [
            (0x3c00, 1.0),
            (0x4000, 2.0),
            (0x3800, 0.5),
            (0xc400, -4.0),
            (0, 0.0),
        ] {
            assert_eq!(f16_to_f32(bits), v);
        }
        assert_eq!(f16_to_f32(1), (-24f32).exp2());
    }
}
