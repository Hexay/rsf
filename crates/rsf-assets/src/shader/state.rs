//! Per-pass fixed-function state (`SerializedShaderState`). Each value is a constant or names
//! the material float that drives it (`ZWrite [_ZWrite]`).

use crate::object::Value;

/// A state value: `value` unless `property` names a material float.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Driven {
    pub value: f32,
    pub property: Option<String>,
}

impl Driven {
    pub(super) fn parse(v: Option<&Value<'_>>) -> Self {
        let value = v
            .and_then(|v| v.get("val"))
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as f32;
        let property = v
            .and_then(|v| v.get("name"))
            .and_then(Value::as_str)
            // Unity writes `<noninit>` for a constant.
            .filter(|s| !s.is_empty() && *s != "<noninit>")
            .map(str::to_string);
        Self { value, property }
    }

    /// The effective value for a material; `float` looks up the material (then shader default).
    pub fn resolve(&self, float: impl Fn(&str) -> Option<f32>) -> f32 {
        self.property
            .as_deref()
            .and_then(float)
            .unwrap_or(self.value)
    }
}

/// Unity `BlendMode`.
pub mod blend {
    pub const ZERO: f32 = 0.0;
    pub const ONE: f32 = 1.0;
    pub const SRC_ALPHA: f32 = 5.0;
    pub const ONE_MINUS_SRC_ALPHA: f32 = 10.0;
}

/// Unity `CullMode`.
pub mod cull {
    pub const OFF: f32 = 0.0;
    pub const FRONT: f32 = 1.0;
    pub const BACK: f32 = 2.0;
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RenderState {
    pub src_blend: Driven,
    pub dst_blend: Driven,
    pub src_blend_alpha: Driven,
    pub dst_blend_alpha: Driven,
    pub blend_op: Driven,
    pub color_mask: Driven,
    pub z_write: Driven,
    /// Unity `CompareFunction` (4 = LessEqual).
    pub z_test: Driven,
    pub cull: Driven,
    pub offset_factor: Driven,
    pub offset_units: Driven,
    pub alpha_to_mask: Driven,
}

impl RenderState {
    pub(super) fn parse(v: &Value<'_>) -> Self {
        let rt = v.get("rtBlend0");
        let b = |k: &str| Driven::parse(rt.and_then(|rt| rt.get(k)));
        let s = |k: &str| Driven::parse(v.get(k));
        Self {
            src_blend: b("srcBlend"),
            dst_blend: b("destBlend"),
            src_blend_alpha: b("srcBlendAlpha"),
            dst_blend_alpha: b("destBlendAlpha"),
            blend_op: b("blendOp"),
            color_mask: b("colMask"),
            z_write: s("zWrite"),
            z_test: s("zTest"),
            cull: s("culling"),
            offset_factor: s("offsetFactor"),
            offset_units: s("offsetUnits"),
            alpha_to_mask: s("alphaToMask"),
        }
    }

    /// One line, e.g. `Blend 5 10 ZWrite [_ZWrite]=1 ZTest 4 Cull [_Cull]=2`.
    pub fn summary(&self) -> String {
        let d = |d: &Driven| match &d.property {
            Some(p) => format!("[{p}]={}", d.value),
            None => format!("{}", d.value),
        };
        format!(
            "Blend {} {} ZWrite {} ZTest {} Cull {} ColorMask {}",
            d(&self.src_blend),
            d(&self.dst_blend),
            d(&self.z_write),
            d(&self.z_test),
            d(&self.cull),
            d(&self.color_mask)
        )
    }
}

/// `Queue` tag -> number: `Transparent+1` = 3001. Unknown names fall back to Geometry.
pub fn queue_number(tag: &str) -> i32 {
    let split = tag.find(['+', '-']).unwrap_or(tag.len());
    let (name, offset) = tag.split_at(split);
    let base = match name.trim().to_ascii_lowercase().as_str() {
        "background" => 1000,
        "alphatest" => 2450,
        "transparent" => 3000,
        "overlay" => 4000,
        _ => 2000,
    };
    base + offset.trim().parse::<i32>().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_tags() {
        assert_eq!(queue_number("Geometry"), 2000);
        assert_eq!(queue_number("Transparent+1"), 3001);
        assert_eq!(queue_number("AlphaTest-50"), 2400);
        assert_eq!(queue_number("Overlay"), 4000);
    }

    #[test]
    fn driven_prefers_the_material() {
        let d = Driven {
            value: 2.0,
            property: Some("_Cull".into()),
        };
        assert_eq!(d.resolve(|k| (k == "_Cull").then_some(0.0)), 0.0);
        assert_eq!(d.resolve(|_| None), 2.0);
    }
}
