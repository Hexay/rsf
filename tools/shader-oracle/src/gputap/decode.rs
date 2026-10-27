//! Captured constant-buffer bytes as named state.json values (docs/client/STATE-DUMP.md § value
//! encoding), and the frame's globals: every global-named value, last write wins, with the
//! distinct values listed when draws disagree.

use rsf_assets::shader::params::{CBuffer, Field, ParamType};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};

/// Array elements kept per field (bone palettes and sample kernels run to hundreds).
pub const MAX_ELEMENTS: usize = 64;

/// Per-object values Unity's renderer sets for each draw: not globals even when undeclared.
const PER_DRAW: &[&str] = &[
    "unity_ObjectToWorld", "unity_WorldToObject", "unity_LODFade", "unity_WorldTransformParams",
    "unity_RenderingLayer", "unity_LightmapST", "unity_DynamicLightmapST", "unity_LightData",
    "unity_LightIndices", "unity_ProbesOcclusion", "unity_SpecCube0_", "unity_SpecCube1_",
    "unity_SHA", "unity_SHB", "unity_SHC", "unity_ProbeVolume", "unity_MatrixPreviousM",
    "unity_MotionVectorsParams", "unity_4Light", "unity_LightColor", "unity_LightPosition",
    "unity_LightAtten", "unity_SpotDirection",
];

pub fn fnv64(b: &[u8]) -> String {
    let h = b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{h:016x}")
}

fn scalar(b: &[u8], at: usize, ty: ParamType) -> Option<Value> {
    let w = b.get(at..at + 4)?;
    let w = [w[0], w[1], w[2], w[3]];
    Some(match ty {
        ParamType::Int | ParamType::Short => json!(i32::from_le_bytes(w)),
        ParamType::UInt | ParamType::Bool => json!(u32::from_le_bytes(w)),
        _ => {
            let f = f32::from_le_bytes(w) as f64;
            if f.is_finite() { json!(f) } else { Value::Null }
        }
    })
}

fn kind(f: &Field) -> &'static str {
    match (f.rows > 1, f.cols > 1, f.ty) {
        (true, _, _) => "matrix",
        (false, true, _) => "vector",
        (false, false, ParamType::Int | ParamType::UInt | ParamType::Bool | ParamType::Short) => "int",
        _ => "float",
    }
}

/// One field's value read at its offset: scalars bare, vectors `cols` numbers, matrices their
/// registers in buffer order (Unity's D3D11 matrices are column-major, so a float4x4 gives 16
/// numbers column by column), arrays a list of those. None when the bytes stop short.
pub fn field(f: &Field, b: &[u8]) -> Option<(&'static str, Value)> {
    let regs = f.rows.max(1) as usize;
    let cols = f.cols.clamp(1, 4) as usize;
    let element = |at: usize| -> Option<Value> {
        let nums: Option<Vec<Value>> = (0..regs)
            .flat_map(|r| (0..cols).map(move |c| at + 16 * r + 4 * c))
            .map(|o| scalar(b, o, f.ty))
            .collect();
        let nums = nums?;
        Some(if nums.len() == 1 { nums.into_iter().next()? } else { Value::Array(nums) })
    };
    let base = f.offset as usize;
    let v = if f.array > 1 {
        let n = (f.array as usize).min(MAX_ELEMENTS);
        let items: Vec<Value> = (0..n).map_while(|i| element(base + 16 * regs * i)).collect();
        if items.is_empty() {
            return None;
        }
        Value::Array(items)
    } else {
        element(base)?
    };
    Some((kind(f), v))
}

/// Named values of a stage's bound buffers: `(cbuffer name, field name, type, value)`.
pub fn cbuffer_values(layouts: &[(u32, CBuffer)], bound: &[(u32, Vec<u8>)]) -> Vec<(String, String, &'static str, Value)> {
    let mut out = Vec::new();
    for (slot, cb) in layouts {
        let Some((_, bytes)) = bound.iter().find(|(s, _)| s == slot) else {
            continue;
        };
        for f in &cb.fields {
            if let Some((ty, v)) = field(f, bytes) {
                out.push((cb.name.clone(), f.name.clone(), ty, v));
            }
        }
    }
    out
}

/// A value a material, the instancing path or the renderer's per-object setup owns is not a
/// global.
pub fn is_global(cbuffer: &str, name: &str, props: &HashSet<String>) -> bool {
    !(props.contains(name)
        || cbuffer == "UnityPerMaterial"
        || cbuffer.starts_with("UnityPerDraw")
        || cbuffer.starts_with("UnityInstancing")
        || name.starts_with("unity_Builtins")
        || PER_DRAW.iter().any(|p| name.starts_with(p)))
}

struct Seen {
    ty: &'static str,
    last: Value,
    values: Vec<(Value, usize)>,
}

/// Last write wins per name; every distinct value counted.
#[derive(Default)]
pub struct Accum {
    names: BTreeMap<String, Seen>,
}

impl Accum {
    pub fn add(&mut self, name: &str, ty: &'static str, v: &Value) {
        let s = self.names.entry(name.to_string()).or_insert_with(|| Seen { ty, last: Value::Null, values: Vec::new() });
        s.ty = ty;
        s.last = v.clone();
        match s.values.iter_mut().find(|(x, _)| x == v) {
            Some(e) => e.1 += 1,
            None => s.values.push((v.clone(), 1)),
        }
    }

    /// `{ name: { type, value[, conflicts: [{ value, draws }]] } }`.
    pub fn json(&self) -> Map<String, Value> {
        let mut out = Map::new();
        for (name, s) in &self.names {
            let mut e = json!({ "type": s.ty, "value": s.last });
            if s.values.len() > 1 {
                e["conflicts"] = s.values.iter().map(|(v, n)| json!({ "value": v, "draws": n })).collect();
            }
            out.insert(name.clone(), e);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(name: &str, offset: u32, rows: u32, cols: u32, array: u32, ty: ParamType) -> Field {
        Field { name: name.into(), offset, rows, cols, array, ty }
    }

    fn bytes(v: &[f32]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    #[test]
    fn fnv64_matches_reference() {
        assert_eq!(fnv64(b""), "cbf29ce484222325");
        assert_eq!(fnv64(b"a"), "af63dc4c8601ec8c");
    }

    #[test]
    fn decodes_scalars_vectors_matrices_arrays() {
        let b = bytes(&(0..64).map(|i| i as f32).collect::<Vec<_>>());
        assert_eq!(field(&f("s", 8, 1, 1, 0, ParamType::Float), &b), Some(("float", json!(2.0))));
        assert_eq!(field(&f("v", 16, 1, 3, 0, ParamType::Float), &b), Some(("vector", json!([4.0, 5.0, 6.0]))));
        let (ty, m) = field(&f("m", 32, 4, 4, 0, ParamType::Float), &b).unwrap();
        assert_eq!(ty, "matrix");
        assert_eq!(m.as_array().unwrap().len(), 16);
        assert_eq!(m[4], json!(12.0));
        let (_, a) = field(&f("a", 0, 1, 2, 3, ParamType::Float), &b).unwrap();
        assert_eq!(a, json!([[0.0, 1.0], [4.0, 5.0], [8.0, 9.0]]));
        let ib: Vec<u8> = (-3i32).to_le_bytes().to_vec();
        assert_eq!(field(&f("i", 0, 1, 1, 0, ParamType::Int), &ib), Some(("int", json!(-3))));
        assert_eq!(field(&f("past", 252, 1, 4, 0, ParamType::Float), &b), None);
    }

    #[test]
    fn globals_exclude_material_and_per_draw_values() {
        let props: HashSet<String> = ["_Color".to_string()].into();
        assert!(is_global("$Globals", "_SunDirection", &props));
        assert!(!is_global("$Globals", "_Color", &props));
        assert!(!is_global("UnityPerDraw", "_Anything", &props));
        assert!(!is_global("$Globals", "unity_ObjectToWorld", &props));
        assert!(!is_global("$Globals", "unity_SHAr", &props));
    }

    #[test]
    fn last_write_wins_and_conflicts_listed() {
        let mut a = Accum::default();
        a.add("_X", "float", &json!(1.0));
        a.add("_X", "float", &json!(2.0));
        a.add("_X", "float", &json!(1.0));
        a.add("_Y", "float", &json!(5.0));
        let j = a.json();
        assert_eq!(j["_X"]["value"], json!(1.0));
        assert_eq!(j["_X"]["conflicts"], json!([{ "value": 1.0, "draws": 2 }, { "value": 2.0, "draws": 1 }]));
        assert!(j["_Y"].get("conflicts").is_none());
    }
}
