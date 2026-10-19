//! The procedural-map scene's global post-processing Volumes (Rust Render Pipeline): each enabled
//! Volume's priority, weight and VolumeProfile, and every component's overridden parameters.
//! Blending them (Unity's volume stack) is rsf-game's job.

use crate::behaviour;
use crate::object::Value;
use crate::resolve::{Resolver, SectionId};
use std::collections::BTreeMap;
use std::io;

/// One overridden volume parameter: scalars in `[0]`, vectors/colours as x y z w (r g b a).
pub type Param = [f32; 4];

#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    /// Script class name without namespace, e.g. `ToneMapping`.
    pub kind: String,
    pub active: bool,
    /// Overridden parameters only (`m_OverrideState` 1), by field name.
    pub params: BTreeMap<String, Param>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Volume {
    pub profile: String,
    pub priority: f32,
    pub weight: f32,
    pub components: Vec<Component>,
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

fn component(v: &Value<'_>, kind: String) -> Component {
    let mut params = BTreeMap::new();
    if let Value::Map(m) = v {
        for (k, p) in m {
            let overridden = p.get("m_OverrideState").and_then(Value::as_i64) == Some(1);
            if let (true, Some(val)) = (overridden, p.get("m_Value").and_then(param)) {
                params.insert(k.clone(), val);
            }
        }
    }
    Component {
        kind,
        active: v.get("active").and_then(Value::as_i64) != Some(0),
        params,
    }
}

/// Enabled global Volumes of a scene section, highest priority last.
pub fn scene_volumes<B: AsRef<[u8]>>(
    res: &Resolver<'_, B>,
    scene: SectionId,
) -> io::Result<Vec<Volume>> {
    let mut out = Vec::new();
    for b in behaviour::in_section(res, scene, &["Volume"])? {
        let v = behaviour::fields(res, b.at)?;
        let int = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(0);
        let float = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        if !b.enabled || int("m_IsGlobal") != 1 {
            continue;
        }
        let Some(profile_at) = v
            .get("sharedProfile")
            .and_then(Value::as_asset_ref)
            .map(|r| res.resolve(scene, r))
            .transpose()?
            .flatten()
        else {
            continue;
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
            components.push(component(&behaviour::fields(res, at)?, kind));
        }
        out.push(Volume {
            profile: profile
                .get("m_Name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            priority: float("priority"),
            weight: float("weight"),
            components,
        });
    }
    out.sort_by(|a, b| a.priority.total_cmp(&b.priority));
    Ok(out)
}
