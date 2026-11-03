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
    /// `ammoPrefabs[].item` shortnames (`AdminReload`'s index).
    pub ammo_prefabs: Vec<String>,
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
    pub clipping: Clipping,
    /// `Cannon.AmmoPrefab`'s path (a Mortar reads its `ServerProjectile` for the launch speed).
    pub ammo_prefab: Option<String>,
    pub fuse_light_time: f32,
    /// `Cannon.mountedProtection`'s name.
    pub mounted_protection: Option<String>,
    pub mortar: MortarFields,
}

/// `Mortar`'s firing fields.
#[derive(Debug, Clone, PartialEq)]
pub struct MortarFields {
    pub min_max_distance: (f32, f32),
    /// `distanceRandomnessCurve`, `…XCurve`, `…ZCurve`: AnimationCurve keys.
    pub randomness: [Vec<[f32; 4]>; 3],
    pub shot_pitch_recoil: (f32, f32),
    pub condition_loss_per_shot: f32,
}

fn mortar(v: &Value) -> MortarFields {
    let c = |k| super::weapon::curve(v, k);
    MortarFields {
        min_max_distance: pair(v, "minMaxDistance", (0.0, 200.0)),
        randomness: [c("distanceRandomnessCurve"), c("distanceRandomnessXCurve"), c("distanceRandomnessZCurve")],
        shot_pitch_recoil: pair(v, "shotPitchRecoilMinMax", (0.0, 2.5)),
        condition_loss_per_shot: f(v, "conditionLossPerShot", 0.0),
    }
}

/// `BaseMountable`'s seat clipping fields (`IsSeatClipping`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clipping {
    /// `clippingAndVisChecks`
    pub checks: bool,
    /// `clippingCheckRadius`, already capped by `customPlayerCollider.radius` when
    /// `modifiesPlayerCollider`.
    pub radius: f32,
    /// `clippingChecksLocation == HeadOnly`
    pub head_only: bool,
}

fn clipping(v: &Value) -> Clipping {
    let mut radius = f(v, "clippingCheckRadius", 0.4);
    if b(v, "modifiesPlayerCollider", false) {
        radius = radius.min(v.get("customPlayerCollider").map_or(0.0, |c| f(c, "radius", 0.0)));
    }
    Clipping {
        checks: b(v, "clippingAndVisChecks", false),
        radius,
        head_only: v.get("clippingChecksLocation").and_then(Value::as_str).is_none_or(|s| s == "HeadOnly"),
    }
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
    let ammo_prefabs = v.get("ammoPrefabs").and_then(Value::as_array).map_or_else(Vec::new, |a| {
        a.iter().filter_map(|p| p.get("item")?.as_str()).map(|s| super::fields::ref_name(s).to_owned()).collect()
    });
    Some(GunFields {
        kind,
        ammo_prefabs,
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
        clipping: clipping(v),
        ammo_prefab: v.get("AmmoPrefab").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
        fuse_light_time: f(v, "fuseLightTime", 3.0),
        mounted_protection: v.get("mountedProtection").and_then(Value::as_str).map(|s| super::fields::ref_name(s).to_owned()),
        mortar: mortar(v),
    })
}
