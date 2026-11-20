//! Every grade skin's `ConditionalModel`s from the truth dump's conditional.json
//! (`PrefabAttribute.server.FindAll<ConditionalModel>(skin)`: the model-state bits, in order).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use rsf_physics::{Quat, Vec3, v3};
use serde_json::Value as Json;

use crate::Error;
use crate::truth::StringPool;

/// `ModelConditionTest_RoofLeft/Right.ShapeType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Any,
    Square,
    Triangle,
}

/// One `ModelConditionTest`, with what its `AttributeSetup` resolved.
#[derive(Debug, Clone, PartialEq)]
pub enum Cond {
    Wall,
    WallTriangleLeft,
    WallTriangleRight,
    WallCornerLeft,
    WallCornerRight,
    /// The `foundation-top` socket its rotation picked.
    FoundationSide(String),
    FoundationCornerLeft(String),
    FoundationCornerRight(String),
    RoofTop,
    RoofBottom,
    RoofTriangle,
    /// `AngleType` as its integer value (`None` = -1), `ShapeType`.
    RoofLeft { angle: i32, shape: Shape },
    RoofRight { angle: i32, shape: Shape },
    RampHigh,
    RampLow,
    SpiralStairs,
    Inside,
    Outside,
    Wallpaper { wants: bool, soft_side: bool },
    Variant { seed: u64, index: u64, count: u64 },
    /// `ModelConditionTest_True/False`: another model's `RunTests`, negated for False.
    Ref { model: usize, negate: bool },
    /// A test type this port does not know: fails, as a missing reference would.
    Unknown(String),
}

#[derive(Debug, Clone)]
pub struct Model {
    pub prefab_id: u32,
    pub on_server: bool,
    /// `worldPosition` / `worldRotation`: the pose under the block (`InstantiateSkin`).
    pub position: Vec3,
    pub rotation: Quat,
    pub conditions: Vec<Cond>,
}

/// Skin prefab id → its models in bit order.
#[derive(Debug, Clone, Default)]
pub struct ConditionalDefs(pub HashMap<u32, Arc<Vec<Model>>>);

impl ConditionalDefs {
    /// `<truth>/conditional.json`; none (no conditional models anywhere) when an older dump lacks it.
    pub fn load(truth: &Path, pool: &StringPool) -> Result<Self, Error> {
        let p = truth.join("conditional.json");
        if !p.exists() {
            tracing::warn!("{}: missing (task truth) — walls and roofs get no colliders", p.display());
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let json: Json = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(Self::from_json(&json, pool))
    }

    pub fn from_json(json: &Json, pool: &StringPool) -> Self {
        let mut out = HashMap::new();
        for s in json.as_array().into_iter().flatten() {
            let skin = s["skin"].as_str().unwrap_or_default().to_ascii_lowercase();
            let raw = s["models"].as_array().cloned().unwrap_or_default();
            if raw.is_empty() {
                continue;
            }
            let names: Vec<&str> = raw.iter().map(|m| m["name"].as_str().unwrap_or_default()).collect();
            let models = raw
                .iter()
                .map(|m| Model {
                    prefab_id: pool.get(&m["prefab"].as_str().unwrap_or_default().to_ascii_lowercase()),
                    on_server: m["onServer"].as_bool().unwrap_or(true),
                    position: vec3(&m["position"]),
                    rotation: quat(&m["rotation"]),
                    conditions: m["conditions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|c| cond(c, &skin, &names))
                        .collect(),
                })
                .collect();
            out.insert(pool.get(&skin), Arc::new(models));
        }
        Self(out)
    }
}

fn vec3(j: &Json) -> Vec3 {
    let f = |k: &str| j[k].as_f64().unwrap_or(0.0) as f32;
    v3(f("x"), f("y"), f("z"))
}

fn quat(j: &Json) -> Quat {
    let f = |k: &str| j[k].as_f64().unwrap_or(0.0) as f32;
    rsf_physics::quat(f("x"), f("y"), f("z"), f("w"))
}

fn shape(j: &Json) -> Shape {
    match j.as_str() {
        Some("Square") => Shape::Square,
        Some("Triangle") => Shape::Triangle,
        _ => Shape::Any,
    }
}

/// `RoofLeft.AngleType` names → values.
fn angle(j: &Json) -> i32 {
    match j.as_str().unwrap_or("None") {
        "Straight" => 0,
        "Convex60" => 60,
        "Convex90" => 90,
        "Convex120" => 120,
        "Concave30" => -30,
        "Concave60" => -60,
        "Concave90" => -90,
        "Concave120" => -120,
        _ => -1,
    }
}

/// port: ModelConditionTest_FoundationSide.AttributeSetup — the socket
/// facing `worldRotation * right`, `suffix` "" (foundation-top) or "-l" / "-r" (corner).
/// port: ModelConditionTest_FoundationCornerLeft.AttributeSetup
/// port: ModelConditionTest_FoundationCornerRight.AttributeSetup
#[crate::probe::hit]
fn foundation_socket(c: &Json, skin: &str, kind: &str, suffix: &str) -> String {
    let r = quat(&c["$worldRotation"]).rotate(v3(1.0, 0.0, 0.0));
    let mut n = "";
    if skin.contains("foundation.triangle") {
        if r.z < -0.9 {
            n = "1";
        }
        if r.x < -0.1 {
            n = "2";
        }
        if r.x > 0.1 {
            n = "3";
        }
        return if n.is_empty() { String::new() } else { format!("foundation.triangle/sockets/{kind}/{n}{suffix}") };
    }
    if r.z < -0.9 {
        n = "1";
    }
    if r.z > 0.9 {
        n = "3";
    }
    if r.x < -0.9 {
        n = "2";
    }
    if r.x > 0.9 {
        n = "4";
    }
    if n.is_empty() { String::new() } else { format!("foundation/sockets/{kind}/{n}{suffix}") }
}

fn cond(c: &Json, skin: &str, names: &[&str]) -> Cond {
    let ty = c["$type"].as_str().unwrap_or_default();
    let b = |k: &str, d: bool| c[k].as_bool().unwrap_or(d);
    let u = |k: &str, d: u64| c[k].as_u64().unwrap_or(d);
    let reference = |negate: bool| {
        let r = c["reference"].as_str().unwrap_or_default();
        names
            .iter()
            .position(|n| *n == r)
            .map_or_else(|| Cond::Unknown(format!("{ty} → {r}")), |model| Cond::Ref { model, negate })
    };
    match ty.strip_prefix("ModelConditionTest_").unwrap_or(ty) {
        "Wall" => Cond::Wall,
        "WallTriangleLeft" => Cond::WallTriangleLeft,
        "WallTriangleRight" => Cond::WallTriangleRight,
        "WallCornerLeft" => Cond::WallCornerLeft,
        "WallCornerRight" => Cond::WallCornerRight,
        "FoundationSide" => Cond::FoundationSide(foundation_socket(c, skin, "foundation-top", "")),
        "FoundationCornerLeft" => Cond::FoundationCornerLeft(foundation_socket(c, skin, "corner", "-l")),
        "FoundationCornerRight" => Cond::FoundationCornerRight(foundation_socket(c, skin, "corner", "-r")),
        "RoofTop" => Cond::RoofTop,
        "RoofBottom" => Cond::RoofBottom,
        "RoofTriangle" => Cond::RoofTriangle,
        "RoofLeft" => Cond::RoofLeft { angle: angle(&c["angle"]), shape: shape(&c["shape"]) },
        "RoofRight" => Cond::RoofRight { angle: angle(&c["angle"]), shape: shape(&c["shape"]) },
        "RampHigh" => Cond::RampHigh,
        "RampLow" => Cond::RampLow,
        "SpiralStairs" => Cond::SpiralStairs,
        "Inside" => Cond::Inside,
        "Outside" => Cond::Outside,
        "Wallpaper" => Cond::Wallpaper { wants: b("wantsWallpaper", true), soft_side: b("softSide", false) },
        "Variant" => Cond::Variant { seed: u("VariantSeed", 0), index: u("VariantIndex", 0), count: u("VariantCount", 3) },
        "True" => reference(false),
        "False" => reference(true),
        _ => Cond::Unknown(ty.to_owned()),
    }
}
