//! The `RootMotionData` curves' keys, by asset name, from truth gen2.json's `rootMotion` (tools/truth
//! `Gen2RootMotion.cs`). They are Facepunch's data: read from out/truth at startup, never tracked
//! (ai-gen2-fill copies only key counts). The host evaluates them (`rsf_farm::curve`).

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

use crate::montage::Clip;
use crate::root_motion::{CurveId, RootMotionData};

pub const FILE: &str = "gen2.json";

/// A `RootMotionData` curve field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    XMotion,
    YMotion,
    ZMotion,
    YRotation,
}

const FIELDS: [(Curve, &str); 4] = [
    (Curve::XMotion, "xMotionCurve"),
    (Curve::YMotion, "yMotionCurve"),
    (Curve::ZMotion, "zMotionCurve"),
    (Curve::YRotation, "yRotationCurve"),
];

/// Keys `[time, value, inTangent, outTangent]` in time order.
pub type Keys = Vec<[f32; 4]>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MotionCurves {
    by_name: HashMap<String, [Option<Keys>; 4]>,
    /// `<asset>.<field>` of each curve left out: weighted keys or a wrap mode other than Clamp /
    /// ClampForever, which the evaluator doesn't port.
    pub skipped: Vec<String>,
}

impl MotionCurves {
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_gen2(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn from_gen2(json: &str) -> Result<Self, String> {
        let j: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let table = j.get("rootMotion").and_then(Value::as_object).ok_or("no rootMotion table")?;
        let mut out = Self::default();
        for (name, rm) in table {
            let curves = FIELDS.map(|(_, field)| {
                let c = rm.get(field).filter(|c| !c.is_null())?;
                let keys = clamped_keys(c);
                if keys.is_none() {
                    out.skipped.push(format!("{name}.{field}"));
                }
                keys
            });
            out.by_name.insert(name.clone(), curves);
        }
        Ok(out)
    }

    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    /// `rm.<curve>`'s keys; None for an unknown asset, a null curve or a skipped one.
    pub fn keys(&self, rm: &str, curve: Curve) -> Option<&[[f32; 4]]> {
        let i = FIELDS.iter().position(|(c, _)| *c == curve)?;
        self.by_name.get(rm)?[i].as_deref()
    }

    /// Asset `rm` as the player holds it: each curve's [`CurveId`] is its [`Curve::of`] index,
    /// None where [`Self::keys`] has none.
    pub fn data(&self, rm: &str, in_place: Option<Clip>) -> RootMotionData {
        let id = |c: Curve| self.keys(rm, c).map(|_| c as CurveId);
        RootMotionData {
            name: rm.to_owned(),
            in_place,
            x_motion: id(Curve::XMotion),
            y_motion: id(Curve::YMotion),
            z_motion: id(Curve::ZMotion),
            y_rotation: id(Curve::YRotation),
        }
    }
}

impl Curve {
    /// The curve a [`MotionCurves::data`] id names.
    pub fn of(id: CurveId) -> Option<Curve> {
        FIELDS.get(id as usize).map(|(c, _)| *c)
    }
}

/// A curve's keys when every key is unweighted and both wrap modes clamp.
fn clamped_keys(c: &Value) -> Option<Keys> {
    let clamps = |k: &str| matches!(c.get(k).and_then(Value::as_str), Some("Clamp" | "ClampForever"));
    if !clamps("preWrapMode") || !clamps("postWrapMode") {
        return None;
    }
    c.get("keys")?
        .as_array()?
        .iter()
        .map(|k| {
            let k = k.as_array()?;
            if k.get(6).and_then(Value::as_str) != Some("None") {
                return None;
            }
            Some([num(k.first()?)?, num(k.get(1)?)?, num(k.get(2)?)?, num(k.get(3)?)?])
        })
        .collect()
}

/// A Newtonsoft float: a number, or `"Infinity"` / `"-Infinity"` / `"NaN"` (FloatFormatHandling.String).
fn num(v: &Value) -> Option<f32> {
    match v {
        Value::Number(n) => n.as_f64().map(|f| f as f32),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_curves_from_gen2() -> Result<(), String> {
        let j = r#"{"rootMotion": {"a_rm": {
            "zMotionCurve": {"keys": [[0.0, 1.5, 0.0, "Infinity", 0.33, 0.33, "None"], [1.0, 2.0, 0.0, 0.0, 0.33, 0.33, "None"]],
                "preWrapMode": "ClampForever", "postWrapMode": "ClampForever"},
            "yRotationCurve": {"keys": [[0.0, 1.0, 0.0, 0.0, 0.33, 0.33, "Both"]], "preWrapMode": "ClampForever", "postWrapMode": "ClampForever"},
            "xMotionCurve": {"keys": [], "preWrapMode": "Loop", "postWrapMode": "ClampForever"},
            "yMotionCurve": null}}}"#;
        let m = MotionCurves::from_gen2(j)?;
        assert_eq!(m.keys("a_rm", Curve::ZMotion), Some(&[[0.0, 1.5, 0.0, f32::INFINITY], [1.0, 2.0, 0.0, 0.0]][..]));
        assert_eq!(m.keys("a_rm", Curve::YMotion), None);
        assert_eq!(m.keys("b_rm", Curve::ZMotion), None);
        assert_eq!(m.skipped, ["a_rm.xMotionCurve", "a_rm.yRotationCurve"]);
        let d = m.data("a_rm", None);
        assert_eq!((d.x_motion, d.y_motion, d.z_motion, d.y_rotation), (None, None, Some(2), None));
        assert_eq!(d.z_motion.and_then(Curve::of), Some(Curve::ZMotion));
        Ok(())
    }
}
