//! How thrown and launched explosives fly, from placebake's `--weapons-out` file
//! (`explosives.json` next to `combat.json`, docs/server/COMBAT.md § Explosives): the root
//! `Rigidbody` and colliders, and the rocket's `ServerProjectile`.

use std::collections::HashMap;

use serde_json::Value;

/// `ServerProjectile` fields (C# initializers when absent).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerProjectileDef {
    pub speed: f32,
    pub gravity_modifier: f32,
    pub drag: f32,
    pub radius: f32,
    pub scan_range: f32,
}

impl Default for ServerProjectileDef {
    fn default() -> Self {
        Self {
            speed: 15.0,
            gravity_modifier: 1.0,
            drag: 0.0,
            radius: 0.0,
            scan_range: 0.0,
        }
    }
}

/// An explosive prefab's physics; a prefab missing from the file flies as a 5 cm ball under
/// gravity without drag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyDef {
    pub server_projectile: Option<ServerProjectileDef>,
    pub use_gravity: bool,
    pub drag: f32,
    /// Half the smallest extent of the root collider: the swept sphere standing in for it.
    pub radius: f32,
}

impl Default for BodyDef {
    fn default() -> Self {
        Self {
            server_projectile: None,
            use_gravity: true,
            drag: 0.0,
            radius: 0.05,
        }
    }
}

fn f(v: &Value, key: &str) -> Option<f32> {
    v.get(key).and_then(Value::as_f64).map(|x| x as f32)
}

fn collider_radius(c: &Value) -> Option<f32> {
    if let Some(r) = f(c, "m_Radius") {
        return Some(r);
    }
    let s = c.get("m_Size")?;
    let m = [f(s, "x")?, f(s, "y")?, f(s, "z")?]
        .into_iter()
        .fold(f32::INFINITY, f32::min);
    Some(m * 0.5)
}

/// `explosives.json` → prefab id → body.
pub fn parse(json: &str) -> Result<HashMap<u32, BodyDef>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut out = HashMap::new();
    for p in v["prefabs"].as_array().into_iter().flatten() {
        let Some(id) = p["prefabID"].as_u64() else {
            continue;
        };
        let mut b = BodyDef::default();
        if let Some(sp) = p.get("serverProjectile") {
            let d = ServerProjectileDef::default();
            b.server_projectile = Some(ServerProjectileDef {
                speed: f(sp, "speed").unwrap_or(d.speed),
                gravity_modifier: f(sp, "gravityModifier").unwrap_or(d.gravity_modifier),
                drag: f(sp, "drag").unwrap_or(d.drag),
                radius: f(sp, "radius").unwrap_or(d.radius),
                scan_range: f(sp, "scanRange").unwrap_or(d.scan_range),
            });
        }
        if let Some(rb) = p.get("rigidbody") {
            b.use_gravity = rb.get("m_UseGravity").and_then(Value::as_bool).unwrap_or(true);
            b.drag = f(rb, "m_LinearDamping").or(f(rb, "m_Drag")).unwrap_or(0.0);
        }
        if let Some(r) = p["colliders"].as_array().and_then(|c| c.first()).and_then(collider_radius) {
            b.radius = r;
        }
        out.insert(id as u32, b);
    }
    Ok(out)
}
