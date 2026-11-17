//! A gun's `RecoilProperties` (entities.json inlines the asset under `recoil`) and the aim cone
//! `BaseProjectile.GetAimCone` builds from it.

use serde_json::Value;

use super::projectile::{WeaponFields, b, f};

/// `recoil.GetRecoil()`'s `aimconeCurve.Evaluate(0) · aimconeCurveScale` when it overrides the
/// aim cone: the server never counts `numShotsFired`, so the curve is read at 0. 0 for a dump
/// that names the asset only.
pub fn aimcone_curve(v: &Value) -> f32 {
    let Some(r) = v.get("recoil").filter(|r| r.is_object()) else { return 0.0 };
    let r = r.get("newRecoilOverride").filter(|o| o.is_object()).unwrap_or(r);
    if !b(r, "overrideAimconeWithCurve", false) {
        return 0.0;
    }
    let num = |x: &Value| x.as_f64().map(|n| n as f32).or_else(|| x.as_str()?.parse().ok()).unwrap_or(0.0);
    let key = |k: &Value| [0, 1, 2, 3].map(|i| k.get(i).map_or(0.0, num));
    let keys: Vec<[f32; 4]> = r.get("aimconeCurve").and_then(Value::as_array).map(|a| a.iter().map(key).collect()).unwrap_or_default();
    crate::math::curve::evaluate(&keys, 0.0) * f(r, "aimconeCurveScale", 1.0)
}

impl WeaponFields {
    /// port: BaseProjectile.GetAimCone
    /// Server-side: penalties 0, `aiming || isServer`. `capacity` is the live
    /// `primaryMagazine.capacity` (the prefab's is 0); `sight` = `guns::attachments::sight_aim_cone`.
    #[crate::probe::hit]
    pub fn get_aim_cone(&self, burst: bool, capacity: i32, sight: (f32, f32)) -> f32 {
        let cone = self.aim_cone * if burst { self.internal_burst_aim_cone_scale } else { 1.0 };
        let cone = if capacity > 0 { cone + self.aimcone_curve } else { cone };
        cone * sight.0 + sight.1
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn override_reads_the_curve_at_zero() {
        let v = serde_json::json!({ "recoil": { "overrideAimconeWithCurve": true, "aimconeCurveScale": 1.25,
            "aimconeCurve": [[0.0, -0.0005493164, 6.56, 6.56], [0.5, 1.0, 0.03, 0.03]], "newRecoilOverride": null } });
        assert_eq!(super::aimcone_curve(&v), -0.0005493164f32 * 1.25);
        assert_eq!(super::aimcone_curve(&serde_json::json!({ "recoil": "RecoilProperties:AR.Recoil" })), 0.0);
    }
}
