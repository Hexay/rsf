//! The procedural-map scene's global post-processing Volumes (Rust Render Pipeline): each enabled
//! Volume's priority, weight and VolumeProfile, and every component's overridden parameters.
//! Blending them (Unity's volume stack) is rsf-game's job.

use crate::behaviour;
use crate::object::Value;
use crate::resolve::{Resolver, SectionId};
use crate::typed::Texture2D;
use crate::upload::{self, GpuTexture, Role};
use std::collections::BTreeMap;
use std::io;

/// One overridden volume parameter: scalars in `[0]`, vectors/colours as x y z w (r g b a).
pub type Param = [f32; 4];

/// A Texture2D a volume parameter points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureAt {
    pub section: SectionId,
    pub path_id: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    /// Script class name without namespace, e.g. `ToneMapping`.
    pub kind: String,
    pub active: bool,
    /// Overridden parameters only (`m_OverrideState` 1), by field name.
    pub params: BTreeMap<String, Param>,
    /// Overridden texture parameters that point at an asset (BRP_Bloom `dirtTexture`).
    pub textures: BTreeMap<String, TextureAt>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Volume {
    pub profile: String,
    pub priority: f32,
    pub weight: f32,
    pub components: Vec<Component>,
}

impl Volume {
    pub fn component(&self, kind: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.kind == kind)
    }
}

fn param(v: &Value<'_>) -> Option<Param> {
    if let Some(f) = v.as_f64() {
        return Some([f as f32, 0.0, 0.0, 0.0]);
    }
    let get = |keys: [&str; 4]| -> Option<Param> {
        let first = v.get(keys[0])?.as_f64()?;
        let mut out = [first as f32, 0.0, 0.0, 0.0];
        for (i, k) in keys.iter().enumerate().skip(1) {
            out[i] = v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        }
        Some(out)
    };
    get(["x", "y", "z", "w"]).or_else(|| get(["r", "g", "b", "a"]))
}

fn component<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    from: SectionId,
    v: &Value<'_>,
    kind: String,
) -> io::Result<Component> {
    let (mut params, mut textures) = (BTreeMap::new(), BTreeMap::new());
    if let Value::Map(m) = v {
        for (k, p) in m {
            if p.get("m_OverrideState").and_then(Value::as_i64) != Some(1) {
                continue;
            }
            let Some(value) = p.get("m_Value") else { continue };
            if let Some(val) = param(value) {
                params.insert(k.clone(), val);
            } else if let Some(r) = value.as_asset_ref()
                && let Some(at) = res.resolve(from, r)?
            {
                textures.insert(k.clone(), TextureAt {
                    section: at.section,
                    path_id: at.object.path_id,
                });
            }
        }
    }
    Ok(Component {
        kind,
        active: v.get("active").and_then(Value::as_i64) != Some(0),
        params,
        textures,
    })
}

/// A Volume component's fields (`v`, in `scene`) with its shared profile; None without one.
fn volume<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    scene: SectionId,
    v: &Value<'_>,
) -> io::Result<Option<Volume>> {
    let float = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let Some(profile_at) = v
        .get("sharedProfile")
        .and_then(Value::as_asset_ref)
        .map(|r| res.resolve(scene, r))
        .transpose()?
        .flatten()
    else {
        return Ok(None);
    };
    let profile = behaviour::fields(res, profile_at)?;
    let mut components = Vec::new();
    for r in profile
        .get("components")
        .and_then(Value::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(Value::as_asset_ref)
    {
        let Some(at) = res.resolve(profile_at.section, r)? else {
            continue;
        };
        let Some(cb) = behaviour::behaviour(res, at)? else {
            continue;
        };
        let kind = cb.script.rsplit('.').next().unwrap_or("").to_string();
        components.push(component(res, at.section, &behaviour::fields(res, at)?, kind)?);
    }
    Ok(Some(Volume {
        profile: profile
            .get("m_Name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        priority: float("priority"),
        weight: float("weight"),
        components,
    }))
}

/// Enabled global Volumes of a scene section, highest priority last.
pub fn scene_volumes<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    scene: SectionId,
) -> io::Result<Vec<Volume>> {
    let mut out = Vec::new();
    for b in behaviour::in_section(res, scene, &["Volume"])? {
        let v = behaviour::fields(res, b.at)?;
        if !b.enabled || v.get("m_IsGlobal").and_then(Value::as_i64) != Some(1) {
            continue;
        }
        out.extend(volume(res, scene, &v)?);
    }
    out.sort_by(|a, b| a.priority.total_cmp(&b.priority));
    Ok(out)
}

/// The Volume the scene's `SharpenAndVignetteOverlay` drives (`postVolumeRRP`): the client turns
/// its `SharpenAndVignette` component's sharpen and vignette on from `effects.sharpen` and
/// `effects.vignet`, so it is not among [`scene_volumes`].
pub fn sharpen_vignette_volume<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    scene: SectionId,
) -> io::Result<Option<Volume>> {
    for b in behaviour::in_section(res, scene, &["SharpenAndVignetteOverlay"])? {
        let overlay = behaviour::fields(res, b.at)?;
        let Some(at) = overlay
            .get("postVolumeRRP")
            .and_then(Value::as_asset_ref)
            .map(|r| res.resolve(scene, r))
            .transpose()?
            .flatten()
        else {
            continue;
        };
        if let Some(v) = volume(res, at.section, &behaviour::fields(res, at)?)? {
            return Ok(Some(v));
        }
    }
    Ok(None)
}

/// The texture a volume parameter points at, uploaded as stored (every mip).
pub fn load_texture<B: AsRef<[u8]>>(res: &Resolver<'_, B>, at: TextureAt) -> io::Result<GpuTexture> {
    let s = res.section(at.section)?;
    let o = s
        .by_path_id(at.path_id)
        .ok_or_else(|| io::Error::other(format!("no object {} in its section", at.path_id)))?;
    let t = s
        .typed::<Texture2D<'_>>(o)
        .map_err(|e| io::Error::other(format!("volume texture {}: {e}", at.path_id)))?;
    upload::texture2d(&t, res.bundle(at.section), Role::Color)
}
