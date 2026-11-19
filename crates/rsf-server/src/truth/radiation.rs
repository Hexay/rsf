//! `TriggerRadiation` volumes of the monuments (`radiation.json` from the truth extractor's
//! `radiation` dumper, run on a world that has them: the scene's triggers in their monument's
//! root space). Entity-carried ones (containers, cargo ship, oil rig) only by [`parse_entity_triggers`].

use std::collections::BTreeMap;

use serde_json::Value;

/// One trigger in its monument's space.
#[derive(Debug, Clone, PartialEq)]
pub struct RadiationVolume {
    /// `GetRadiationAmount`: the override when positive, else the tier's.
    pub amount: f32,
    pub bypass_armor: bool,
    pub scale_by_armor: bool,
    pub falloff: f32,
    /// `usePerAxisFalloff`'s `falloffPerAxis`.
    pub per_axis: Option<[f32; 3]>,
    pub shape: Shape,
    pub position: [f32; 3],
    /// x, y, z, w.
    pub rotation: [f32; 4],
    /// Relative to the monument's root.
    pub lossy_scale: [f32; 3],
    pub use_los: bool,
    pub increase_near_center: bool,
    /// `ApplyLocalHeightCheck`'s `MinLocalHeight`.
    pub min_local_height: Option<f32>,
    pub ignore_above_ground: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// `GetRadiationRadius` (the collider's radius × `localScale.Max()` unless unscaled).
    Sphere(f32),
    /// The collider's local centre and size.
    Box { center: [f32; 3], size: [f32; 3] },
}

/// `Radiation.GetRadiation(tier)`.
pub fn tier_amount(tier: &str) -> f32 {
    match tier {
        "NONE" => 0.0,
        "MINIMAL" => 2.0,
        "LOW" => 10.0,
        "MEDIUM" => 25.0,
        "HIGH" => 51.0,
        _ => 1.0,
    }
}

fn f(v: &Value, key: &str) -> f32 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn b(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn v3(v: &Value, key: &str) -> [f32; 3] {
    let o = v.get(key).cloned().unwrap_or(Value::Null);
    [f(&o, "x"), f(&o, "y"), f(&o, "z")]
}

fn shape(t: &Value) -> Option<Shape> {
    let c = t.get("$colliders")?.as_array()?.first()?;
    match c.get("$type")?.as_str()? {
        "SphereCollider" => {
            let scale = v3(t, "$localScale").into_iter().fold(f32::MIN, f32::max);
            let r = f(c, "radius");
            Some(Shape::Sphere(if b(t, "DontScaleRadiationSize") { r } else { r * scale }))
        }
        "BoxCollider" => Some(Shape::Box { center: v3(c, "center"), size: v3(c, "size") }),
        _ => None,
    }
}

fn volume(t: &Value) -> Option<RadiationVolume> {
    let over = f(t, "RadiationAmountOverride");
    let tier = t.get("radiationTier").and_then(Value::as_str).unwrap_or("LOW");
    let q = t.get("$rootLocalRotation").cloned().unwrap_or(Value::Null);
    let (lossy, root) = (v3(t, "$lossyScale"), v3(t, "$rootScale"));
    let rel = |i: usize| if root[i] != 0.0 { lossy[i] / root[i] } else { lossy[i] };
    Some(RadiationVolume {
        amount: if over > 0.0 { over } else { tier_amount(tier) },
        bypass_armor: b(t, "BypassArmor"),
        scale_by_armor: b(t, "ScaleByArmor"),
        falloff: f(t, "falloff"),
        per_axis: b(t, "usePerAxisFalloff").then(|| v3(t, "falloffPerAxis")),
        shape: shape(t)?,
        position: v3(t, "$rootLocalPosition"),
        rotation: [f(&q, "x"), f(&q, "y"), f(&q, "z"), f(&q, "w")],
        lossy_scale: [rel(0), rel(1), rel(2)],
        use_los: b(t, "UseLOSCheck"),
        increase_near_center: t.get("IncreaseDamageNearCenter").and_then(Value::as_bool).unwrap_or(true),
        min_local_height: b(t, "ApplyLocalHeightCheck").then(|| f(t, "MinLocalHeight")),
        ignore_above_ground: b(t, "IgnoreAboveGroundPlayers"),
    })
}

/// Monument prefab path → its active triggers, once per trigger path (every instance of a
/// monument in the dumped world carries the same set).
pub fn parse(json: &Value) -> BTreeMap<String, Vec<RadiationVolume>> {
    let mut out: BTreeMap<String, BTreeMap<String, RadiationVolume>> = BTreeMap::new();
    for t in json.get("scene").and_then(Value::as_array).into_iter().flatten() {
        let root = t.get("$root").and_then(Value::as_str).unwrap_or("");
        if !root.starts_with("assets/") || !b(t, "$active") || !b(t, "$enabled") {
            continue;
        }
        let path = t.get("$fullPath").and_then(Value::as_str).unwrap_or("").to_owned();
        if let Some(v) = volume(t) {
            out.entry(root.to_owned()).or_default().entry(path).or_insert(v);
        }
    }
    out.into_iter().map(|(k, v)| (k, v.into_values().collect())).collect()
}

/// Entity-carried triggers active in the dumped scene (an oil rig's `oil_rig_radiation`: the rig's
/// instance is active, unlike the prefab's), as (root's world position, volume in root space).
pub fn parse_entity_triggers(json: &Value) -> Vec<([f32; 3], RadiationVolume)> {
    let list = json.get("scene").and_then(Value::as_array).into_iter().flatten();
    list.filter(|t| {
        let root = t.get("$root").and_then(Value::as_str).unwrap_or("");
        !root.starts_with("assets/") && b(t, "$active") && b(t, "$enabled")
    })
    .filter_map(|t| Some((v3(t, "$rootPosition"), volume(t)?)))
    .collect()
}

/// Prefab path → its triggers (`$path` below the prefab, volume in prefab space), from `prefabs`.
pub fn parse_prefabs(json: &Value) -> BTreeMap<String, Vec<(String, RadiationVolume)>> {
    let mut out = BTreeMap::new();
    for p in json.get("prefabs").and_then(Value::as_array).into_iter().flatten() {
        let Some(path) = p.get("path").and_then(Value::as_str) else { continue };
        let list = p.get("triggers").and_then(Value::as_array).into_iter().flatten();
        let vols = list.filter_map(|t| Some((t.get("$path")?.as_str()?.to_owned(), volume(t)?))).collect();
        out.insert(path.to_owned(), vols);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radtown_sphere_scales_by_its_local_scale() {
        let v: Value = serde_json::from_str(
            r#"{"scene": [{"$root": "assets/bundled/prefabs/autospawn/monument/medium/radtown_small_3.prefab",
                "$fullPath": "radtown/RadiationSphere (14)", "$active": true, "$enabled": true,
                "$colliders": [{"$type": "SphereCollider", "radius": 0.5}], "$localScale": {"x": 120.5, "y": 120.5, "z": 120.5},
                "$rootLocalPosition": {"x": 1.0, "y": 2.0, "z": 3.0}, "$rootLocalRotation": {"x": 0, "y": 0, "z": 0, "w": 1},
                "radiationTier": "MINIMAL", "RadiationAmountOverride": 0.0, "falloff": 0.2, "IncreaseDamageNearCenter": true},
               {"$root": "cargoshiptest", "$fullPath": "c/r", "$active": true, "$enabled": true}]}"#,
        )
        .unwrap();
        let m = parse(&v);
        assert_eq!(m.len(), 1);
        let r = &m["assets/bundled/prefabs/autospawn/monument/medium/radtown_small_3.prefab"][0];
        assert_eq!((r.amount, r.shape, r.position), (2.0, Shape::Sphere(60.25), [1.0, 2.0, 3.0]));
    }
}
