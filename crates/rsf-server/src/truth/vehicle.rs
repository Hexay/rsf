//! `BaseVehicle` / `BaseMountable` prefab fields the vehicle runtime reads (`crate::vehicle`).

use serde_json::Value;

/// `BaseVehicle.MountPointInfo`.
#[derive(Debug, Clone, PartialEq)]
pub struct MountPoint {
    pub is_driver: bool,
    /// The seat prefab (path, lowercase as dumped).
    pub prefab: String,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct VehicleFields {
    /// `mountPoints` (a vehicle) — empty for a plain mountable.
    pub mount_points: Vec<MountPoint>,
    /// `BaseMountable.maxMountDistance`.
    pub max_mount_distance: f32,
    /// `Bike.poweredBy == Human` (`CanSprint`).
    pub can_sprint: bool,
    /// `Bike.sidecarPhysicsHinge != null` (`hasSidecar`).
    pub has_sidecar: bool,
    /// The `*StoragePrefab` fields (`fuelStoragePrefab`, `rocketStoragePrefab`, …): field name →
    /// child prefab, lowercase (a path, or `Type:name` for a prefab-nested one).
    pub storages: Vec<(String, String)>,
    /// `BaseHelicopter.explosionEffect` / `fireBall` (paths).
    pub explosion_effect: Option<String>,
    pub fireball: Option<String>,
}

fn v3(v: Option<&Value>) -> [f32; 3] {
    ["x", "y", "z"].map(|k| v.and_then(|o| o.get(k)).and_then(Value::as_f64).unwrap_or(0.0) as f32)
}

/// `None` unless the prefab is a `BaseMountable`.
pub fn parse(v: &Value, chain: &[String]) -> Option<VehicleFields> {
    if !chain.iter().any(|c| c == "BaseMountable") {
        return None;
    }
    let mount_points = v
        .get("mountPoints")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|m| {
                    Some(MountPoint {
                        is_driver: m.get("isDriver").and_then(Value::as_bool).unwrap_or(false),
                        prefab: m.get("prefab")?.as_str()?.to_owned(),
                        pos: v3(m.get("pos")),
                        rot: v3(m.get("rot")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(VehicleFields {
        mount_points,
        max_mount_distance: v.get("maxMountDistance").and_then(Value::as_f64).unwrap_or(1.5) as f32,
        can_sprint: v.get("poweredBy").and_then(Value::as_str) == Some("Human"),
        has_sidecar: v.get("sidecarPhysicsHinge").is_some_and(|s| !s.is_null()),
        storages: v
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| k.ends_with("StoragePrefab"))
            .filter_map(|(k, p)| Some((k.clone(), p.as_str()?.to_lowercase())))
            .collect(),
        explosion_effect: v.get("explosionEffect").and_then(Value::as_str).map(str::to_owned),
        fireball: v.get("fireBall").and_then(Value::as_str).map(str::to_owned),
    })
}
