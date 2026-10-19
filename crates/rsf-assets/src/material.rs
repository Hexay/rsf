//! Materials and the textures they bind. A material lists every slot its shader declares, most
//! of them null, so "the albedo" is a search over candidate property names.

use crate::object::{AssetRef, Value};
use std::collections::BTreeMap;

/// A bound texture plus its UV transform (Rust tiles rock and terrain detail maps).
#[derive(Debug, Clone, Copy)]
pub struct TexEnv {
    pub texture: AssetRef,
    pub scale: [f32; 2],
    pub offset: [f32; 2],
}

#[derive(Debug, Clone, Default)]
pub struct Material {
    pub name: String,
    pub shader: Option<AssetRef>,
    /// Only slots that bind a texture; null slots are dropped on read.
    pub textures: BTreeMap<String, TexEnv>,
    pub colors: BTreeMap<String, [f32; 4]>,
    pub floats: BTreeMap<String, f32>,
}

/// Albedo property names, most specific first. `_DetailAlbedoMap` is a tiling overlay, not a
/// base colour; see `DETAIL_SLOTS`.
pub const ALBEDO_SLOTS: &[&str] = &[
    "_MainTex",
    "_BaseMap",
    "_BaseColorMap",
    "_AlbedoMap",
    "_Albedo",
    "_BaseTex",
    "_RockAlbedo",
];

/// Tiling grain multiplied over a low-frequency base albedo at its own `m_Scale`.
pub const DETAIL_SLOTS: &[&str] = &["_DetailAlbedoMap", "_DetailMap", "_DetailTex"];

pub const NORMAL_SLOTS: &[&str] = &[
    "_BumpMap",
    "_NormalMap",
    "_NormalTex",
    "_Normal",
    "_BaseNormalMap",
    "_RockNormal",
];

pub const TINT_SLOTS: &[&str] = &["_Color", "_BaseColor", "_MainColor"];

pub fn parse(v: &Value<'_>) -> Material {
    let saved = v.path("m_SavedProperties");
    let section = |k: &str| saved.and_then(|s| s.get(k));
    Material {
        name: v
            .get("m_Name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        shader: v.get("m_Shader").and_then(Value::as_asset_ref),
        textures: section("m_TexEnvs").map(tex_envs).unwrap_or_default(),
        colors: section("m_Colors").map(colors).unwrap_or_default(),
        floats: section("m_Floats").map(floats).unwrap_or_default(),
    }
}

impl Material {
    pub fn first_of(&self, slots: &[&str]) -> Option<(&str, &TexEnv)> {
        slots.iter().find_map(|s| {
            self.textures
                .get_key_value(*s)
                .map(|(k, v)| (k.as_str(), v))
        })
    }
    pub fn albedo(&self) -> Option<&TexEnv> {
        self.first_of(ALBEDO_SLOTS).map(|(_, t)| t)
    }
    pub fn normal(&self) -> Option<&TexEnv> {
        self.first_of(NORMAL_SLOTS).map(|(_, t)| t)
    }
    pub fn detail(&self) -> Option<&TexEnv> {
        self.first_of(DETAIL_SLOTS).map(|(_, t)| t)
    }

    /// Whether albedo alpha is coverage rather than packed smoothness. Rust's own shaders use
    /// `_OpacityMaskClip`; stock shaders use Unity's `_Mode` (or `_DstBlend` when it's absent).
    pub fn masked(&self) -> bool {
        if self
            .floats
            .get("_OpacityMaskClip")
            .is_some_and(|&c| c > 0.0)
        {
            return true;
        }
        match self.floats.get("_Mode") {
            Some(&mode) => mode != 0.0,
            None => self.floats.get("_DstBlend").is_some_and(|&b| b != 0.0),
        }
    }

    /// Opaque white when no tint is named, Unity's default.
    pub fn tint(&self) -> [f32; 4] {
        TINT_SLOTS
            .iter()
            .find_map(|s| self.colors.get(*s).copied())
            .unwrap_or([1.0; 4])
    }
}

fn tex_envs(v: &Value<'_>) -> BTreeMap<String, TexEnv> {
    let Value::Map(m) = v else {
        return BTreeMap::new();
    };
    m.iter()
        .filter_map(|(name, e)| {
            let texture = e.get("m_Texture").and_then(Value::as_asset_ref)?;
            let env = TexEnv {
                texture,
                scale: xy(e.get("m_Scale"), 1.0),
                offset: xy(e.get("m_Offset"), 0.0),
            };
            Some((name.clone(), env))
        })
        .collect()
}

fn colors(v: &Value<'_>) -> BTreeMap<String, [f32; 4]> {
    let Value::Map(m) = v else {
        return BTreeMap::new();
    };
    m.iter()
        .map(|(name, c)| (name.clone(), rgba(Some(c))))
        .collect()
}

fn floats(v: &Value<'_>) -> BTreeMap<String, f32> {
    let Value::Map(m) = v else {
        return BTreeMap::new();
    };
    m.iter()
        .filter_map(|(n, f)| Some((n.clone(), f.as_f64()? as f32)))
        .collect()
}

fn component(v: Option<&Value<'_>>, key: &str, fallback: f32) -> f32 {
    v.and_then(|v| v.get(key))
        .and_then(Value::as_f64)
        .map_or(fallback, |f| f as f32)
}

fn xy(v: Option<&Value<'_>>, fallback: f32) -> [f32; 2] {
    [component(v, "x", fallback), component(v, "y", fallback)]
}

fn rgba(v: Option<&Value<'_>>) -> [f32; 4] {
    [
        component(v, "r", 1.0),
        component(v, "g", 1.0),
        component(v, "b", 1.0),
        component(v, "a", 1.0),
    ]
}
