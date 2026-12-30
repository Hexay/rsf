//! The vehicle parts of components.json (tools/truth `VehicleDump`), in prefab space: a
//! mountable's mount anchor and dismount points, and its `TriggerHurtNotChild` volumes.

use serde_json::Value;

use rsf_physics::{Quat, Vec3};

/// `BaseMountable.mountAnchor` / `dismountPositions`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MountParts {
    pub anchor: Option<(Vec3, Quat)>,
    pub dismounts: Vec<Vec3>,
    /// `MotorRowboat.stationaryDismounts` (dumps before 2026-11-08 lack them).
    pub stationary: Vec<Vec3>,
    /// `eyePositionOverride` / `eyeCenterOverride`, root-relative.
    pub eye: Option<(Vec3, Quat)>,
    pub eye_center: Option<(Vec3, Quat)>,
}

/// One `TriggerHurtNotChild` with its box collider.
#[derive(Debug, Clone, PartialEq)]
pub struct HurtTrigger {
    pub damage_per_second: f32,
    pub tick_rate: f32,
    pub damage_delay: f32,
    pub damage_type: usize,
    pub ignore_npc: bool,
    pub npc_multiplier: f32,
    /// `TriggerBase.interestLayers` (Unity layer bits).
    pub interest_layers: i32,
    pub hit_impacts: bool,
    pub require_up_axis: bool,
    pub use_source_multiplier: bool,
    /// `SourceEntity` is set in the prefab. Gotcha: the siege weapons' is not, so they have no
    /// `IHurtTriggerUser` (no speed multiplier, the weapon is the initiator) and riders are hurt.
    pub has_source: bool,
    pub ignore_all_vehicle_mounted: bool,
    pub activation_delay: f32,
    /// Switched off in the prefab below the pooled template's `ServerOnly`/`Server` root (siege
    /// tower front/rear, horse front, minicopter kill): on only where code `SetActive`s it (probed:
    /// a fresh siege tower's front/rear never run `OnEnable`).
    pub inactive_self: bool,
    /// Its transform path (`ServerOnly/PlayerHurtFrontTrigger`, `…RearTrigger`, `…RepelTrigger`).
    pub path: String,
    pub center: Vec3,
    pub size: Vec3,
    pub rotation: Quat,
}

pub(super) fn num(v: &Value, key: &str) -> Option<f32> {
    match v.get(key)? {
        Value::Number(n) => n.as_f64().map(|x| x as f32),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

pub(super) fn vec3(v: Option<&Value>) -> Option<Vec3> {
    let v = v?;
    Some(rsf_physics::v3(num(v, "x")?, num(v, "y")?, num(v, "z")?))
}

pub(super) fn quat(v: Option<&Value>) -> Quat {
    let q = |k: &str, d: f32| v.and_then(|v| num(v, k)).unwrap_or(d);
    rsf_physics::quat(q("x", 0.0), q("y", 0.0), q("z", 0.0), q("w", 1.0))
}

fn flag(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// `Rust.DamageType` by name or number.
fn damage_type(v: Option<&Value>) -> Option<usize> {
    match v? {
        Value::Number(n) => n.as_u64().map(|x| x as usize),
        Value::String(s) => super::fields::damage_type(s),
        _ => None,
    }
}

/// A dumped `Pose` (`position`, `rotation`).
pub(super) fn pose(a: &Value) -> Option<(Vec3, Quat)> {
    Some((vec3(a.get("position"))?, quat(a.get("rotation"))))
}

/// Every array field of a node-pose dump (`AttackHeli*`, `*Nodes`): its prefab-space poses (a
/// null entry dropped), and as `<field>.local` its local TRS where dumped.
pub(super) fn named_poses(c: &Value) -> Vec<(String, Vec<(Vec3, Quat)>)> {
    let local = |a: &Value| Some((vec3(a.get("localPosition"))?, quat(a.get("localRotation"))));
    let fields = c.as_object().into_iter().flatten().filter(|(k, _)| !k.starts_with('$'));
    let mut out = Vec::new();
    for (k, a) in fields {
        let Some(list) = a.as_array() else { continue };
        out.push((k.clone(), list.iter().filter_map(pose).collect()));
        let locals: Vec<_> = list.iter().filter_map(local).collect();
        if !locals.is_empty() {
            out.push((format!("{k}.local"), locals));
        }
    }
    out
}

pub fn mount_parts(c: &Value) -> MountParts {
    let anchor = c.get("mountAnchor").filter(|a| !a.is_null()).and_then(pose);
    let points = |key: &str| -> Vec<Vec3> {
        c.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(|p| vec3(Some(p))).collect()).unwrap_or_default()
    };
    let node = |key: &str| c.get(key).filter(|a| !a.is_null()).and_then(pose);
    MountParts { anchor, dismounts: points("dismountPositions"), stationary: points("stationaryDismounts"), eye: node("eyePositionOverride"), eye_center: node("eyeCenterOverride") }
}

/// A server-side `EntityFlag_Toggle` whose events call `GameObject.SetActive`.
#[derive(Debug, Clone, PartialEq)]
pub struct FlagToggle {
    flag: i32,
    /// `flagCheck == Any`.
    any: bool,
    not_flag: i32,
    /// onFlagEnabled's calls: the GameObject's path below the root, the state set.
    enabled: Vec<(String, bool)>,
    disabled: Vec<(String, bool)>,
}

impl FlagToggle {
    /// port: EntityFlag_Toggle.DoUpdate's event, whose calls these are.
    #[crate::probe::hit]
    pub fn calls(&self, flags: i32) -> &[(String, bool)] {
        let set = if self.any { flags & self.flag != 0 } else { flags & self.flag == self.flag };
        if set && flags & self.not_flag == 0 { &self.enabled } else { &self.disabled }
    }
}

/// The state `toggles`' last call under `flags` leaves the GameObject at `path` in; `None` when none sets it.
pub fn set_active(toggles: &[FlagToggle], flags: i32, path: &str) -> Option<bool> {
    toggles.iter().flat_map(|t| t.calls(flags)).rfind(|(p, _)| p == path).map(|c| c.1)
}

/// `None` for a client-side toggle or one that sets no GameObject.
pub fn flag_toggle(c: &Value) -> Option<FlagToggle> {
    if !flag(c, "runServerside", true) {
        return None;
    }
    let calls = |key: &str| -> Vec<(String, bool)> {
        let list = c.get(key).and_then(Value::as_array).into_iter().flatten();
        list.filter(|x| x.get("type").and_then(Value::as_str) == Some("GameObject") && x.get("method").and_then(Value::as_str) == Some("SetActive"))
            .filter_map(|x| Some((x.get("path")?.as_str()?.to_owned(), x.get("bool")?.as_bool()?)))
            .collect()
    };
    // a combined value is dumped as "A, B"
    let bits = |key: &str| c.get(key)?.as_str()?.split(',').map(|n| crate::base::flags::named(n.trim())).try_fold(0, |a, b| Some(a | b?));
    let t = FlagToggle {
        flag: bits("flag")?,
        any: c.get("flagCheck").and_then(Value::as_str) == Some("Any"),
        not_flag: bits("notFlag")?,
        enabled: calls("$onFlagEnabled"),
        disabled: calls("$onFlagDisabled"),
    };
    (!t.enabled.is_empty() || !t.disabled.is_empty()).then_some(t)
}

/// [`HurtTrigger::inactive_self`] from truth `$inactiveSelf` (the off nodes' names).
fn inactive_self(c: &Value) -> bool {
    c.get("$inactiveSelf")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|n| !matches!(n.as_str(), Some("ServerOnly" | "Server"))))
}

/// `None` without a box collider (the only shape the vehicles' hurt triggers use).
pub fn hurt_trigger(c: &Value) -> Option<HurtTrigger> {
    let cols = c.get("$colliders").and_then(Value::as_array)?;
    let b = cols.iter().find(|b| b.get("$type").and_then(Value::as_str) == Some("BoxCollider"))?;
    let scale = vec3(b.get("lossyScale")).unwrap_or(rsf_physics::v3(1.0, 1.0, 1.0));
    Some(HurtTrigger {
        damage_per_second: num(c, "DamagePerSecond").unwrap_or(1.0),
        tick_rate: num(c, "DamageTickRate").unwrap_or(4.0),
        damage_delay: num(c, "DamageDelay").unwrap_or(0.0),
        damage_type: damage_type(c.get("damageType")).unwrap_or(0),
        ignore_npc: flag(c, "ignoreNPC", true),
        npc_multiplier: num(c, "npcMultiplier").unwrap_or(1.0),
        interest_layers: c.get("interestLayers").and_then(Value::as_i64).map_or(rsf_physics::layers::mask::SERVER_PLAYERS, |m| m as i32),
        hit_impacts: flag(c, "triggerHitImpacts", true),
        require_up_axis: flag(c, "RequireUpAxis", false),
        use_source_multiplier: flag(c, "UseSourceEntityDamageMultiplier", true),
        has_source: c.get("SourceEntity").is_some_and(|s| !s.is_null()),
        ignore_all_vehicle_mounted: flag(c, "ignoreAllVehicleMounted", false),
        activation_delay: num(c, "activationDelay").unwrap_or(0.0),
        inactive_self: inactive_self(c),
        path: c.get("$path").and_then(Value::as_str).unwrap_or_default().to_owned(),
        center: vec3(b.get("center"))?,
        size: vec3(b.get("size"))?.mul_elem(scale),
        rotation: quat(b.get("rotation")),
    })
}
