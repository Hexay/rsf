//! How thrown and launched explosives fly, from placebake's `--weapons-out` file
//! (`explosives.json` next to `combat.json`, docs/server/COMBAT.md § Explosives): the root
//! `Rigidbody` and colliders, and the rocket's `ServerProjectile`.

use std::collections::HashMap;

use rsf_physics::Vec3 as PVec3;
use serde_json::Value;

/// `ServerProjectile` fields (C# initializers when absent).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServerProjectileDef {
    pub speed: f32,
    pub gravity_modifier: f32,
    pub drag: f32,
    pub radius: f32,
    pub scan_range: f32,
    /// The prefab's `initialVelocity` (what `FireProjectile` adds `speed` along the aim to).
    pub initial_velocity: PVec3,
    pub run_spawn_hit_checks: bool,
    /// A `MortarServerProjectile` (`serverProjectileType`): takes a lateral curve.
    pub mortar: bool,
    /// A `TorpedoServerProjectile`'s `shallowWaterInaccuracy`, `deepWaterInaccuracy`,
    /// `shallowWaterCutoff`.
    pub torpedo: Option<[f32; 3]>,
}

impl Default for ServerProjectileDef {
    fn default() -> Self {
        Self {
            speed: 15.0,
            gravity_modifier: 1.0,
            drag: 0.0,
            radius: 0.0,
            scan_range: 0.0,
            initial_velocity: PVec3::ZERO,
            run_spawn_hit_checks: false,
            mortar: false,
            torpedo: None,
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

fn vec3(v: &Value) -> Option<PVec3> {
    Some(rsf_physics::v3(f(v, "x")?, f(v, "y")?, f(v, "z")?))
}

/// A serialized Unity bool: `0`/`1` (or a JSON bool).
fn flag(v: &Value, key: &str) -> bool {
    v.get(key).is_some_and(|x| x.as_bool().unwrap_or_else(|| x.as_i64().unwrap_or(0) != 0))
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
                initial_velocity: sp.get("initialVelocity").and_then(vec3).unwrap_or(d.initial_velocity),
                run_spawn_hit_checks: flag(sp, "runSpawnHitChecks"),
                mortar: p["serverProjectileType"].as_str() == Some("MortarServerProjectile"),
                torpedo: (p["serverProjectileType"].as_str() == Some("TorpedoServerProjectile")).then(|| {
                    [f(sp, "shallowWaterInaccuracy").unwrap_or(0.0), f(sp, "deepWaterInaccuracy").unwrap_or(0.0), f(sp, "shallowWaterCutoff").unwrap_or(2.0)]
                }),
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

#[cfg(test)]
mod tests {
    #[test]
    fn a_cannonball_spawn_checks_and_a_mortar_shell_curves() {
        let json = r#"{"prefabs": [
            {"prefabID": 1199568476, "serverProjectileType": "ServerProjectile", "colliders": [],
             "serverProjectile": {"speed": 55.0, "gravityModifier": 2.0, "runSpawnHitChecks": 1,
                                  "initialVelocity": {"x": 0.0, "y": 1.5, "z": 0.0}}},
            {"prefabID": 3093831259, "serverProjectileType": "MortarServerProjectile", "colliders": [],
             "serverProjectile": {"speed": 15.0, "gravityModifier": 0.5, "runSpawnHitChecks": 0}}]}"#;
        let m = super::parse(json).unwrap();
        let ball = m[&1_199_568_476].server_projectile.unwrap();
        assert!(ball.run_spawn_hit_checks && !ball.mortar);
        assert_eq!(ball.initial_velocity, rsf_physics::v3(0.0, 1.5, 0.0));
        let shell = m[&3_093_831_259].server_projectile.unwrap();
        assert!(shell.mortar && !shell.run_spawn_hit_checks);
        assert_eq!(shell.initial_velocity, rsf_physics::Vec3::ZERO);
    }
}
