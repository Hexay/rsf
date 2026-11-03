//! `BallistaGun` / `Cannon` / `Mortar` prefab fields the gun runtime reads (`vehicle::ballista`).
//! Absent fields take the C# field initializer's value.

use serde_json::Value;

use super::projectile::{MagazineDef, b, f, magazine, pair};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GunKind {
    Ballista,
    Cannon,
    Mortar,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GunFields {
    pub kind: GunKind,
    /// `BaseMountable.pitchClamp` / `yawClamp`: (min, max) degrees.
    pub pitch_clamp: (f32, f32),
    pub yaw_clamp: (f32, f32),
    pub turn_sensivity: f32,
    pub is_mounted_on_vehicle: bool,
    pub align_rotation_to_parent: bool,
    pub use_vehicle_parent_yaw: bool,
    pub run_side_checks: bool,
    pub run_bounds_checks: bool,
    pub reload_prevents_aiming: bool,
    /// `RunInLateUpdate` on the server (`Mortar` overrides it to client-only).
    pub run_in_late_update: bool,
    pub reload_time: f32,
    pub sync_aim_dir_on_fire: bool,
    pub sync_aim_dir_on_reload: bool,
    /// `Cannon.reloadAimDirHeight`.
    pub reload_aim_dir_height: f32,
    pub magazine: MagazineDef,
}

/// `None` unless the prefab is a `BallistaGun`.
pub fn parse(v: &Value, chain: &[String]) -> Option<GunFields> {
    let is = |t: &str| chain.iter().any(|c| c == t);
    if !is("BallistaGun") {
        return None;
    }
    let kind = if is("Mortar") {
        GunKind::Mortar
    } else if is("Cannon") {
        GunKind::Cannon
    } else {
        GunKind::Ballista
    };
    Some(GunFields {
        kind,
        pitch_clamp: pair(v, "pitchClamp", (-80.0, 50.0)),
        yaw_clamp: pair(v, "yawClamp", (-80.0, 80.0)),
        turn_sensivity: f(v, "turnSensivity", 2.0),
        is_mounted_on_vehicle: b(v, "isMountedOnVehicle", true),
        align_rotation_to_parent: b(v, "alignRotationToParent", false),
        use_vehicle_parent_yaw: b(v, "useVehicleParentYaw", false),
        run_side_checks: b(v, "runSideChecks", false),
        run_bounds_checks: b(v, "runBoundsChecks", false),
        reload_prevents_aiming: b(v, "reloadPreventsAiming", false),
        run_in_late_update: kind != GunKind::Mortar && b(v, "runInLateUpdate", false),
        reload_time: f(v, "reloadTime", 3.0),
        sync_aim_dir_on_fire: b(v, "syncAimDirOnFire", true),
        sync_aim_dir_on_reload: b(v, "syncAimDirOnReload", true),
        reload_aim_dir_height: f(v, "reloadAimDirHeight", 0.0),
        magazine: magazine(v.get("magazine").unwrap_or(&Value::Null)),
    })
}
