//! The MonoBehaviours the prefab walk reads, recognised by their serialized fields (`m_Script` is
//! resolved only to confirm a destroying component): `RealmedCollider`, the terrain-ignore
//! volumes, `PreventBuildingMonumentTag`, `ColliderInfo`, `RandomDestroy`, `DestroyIfInMonumentNoBuildZone`,
//! `BaseEntity`.

use rsf_assets::{AssetRef, Value};

use super::PartShape;
use super::destroy::DestroyKind;
use super::components::{CLASS_BOX_COLLIDER, vec3};
use crate::math::Vec3;

/// port: RealmedCollider.PreProcess (serverside, `tree.simplified_collider` false — the default):
/// the `ServerCollider` is removed and the `ClientCollider` kept. Trees carry one: a simplified
/// capsule fatter than the trunk mesh, which would block hits on the bark.
pub(super) fn realmed_server_collider(v: &Value<'_>) -> Option<i64> {
    let id = |k: &str| match v.get(k) {
        Some(Value::Pptr(0, id)) => Some(*id),
        _ => None,
    };
    let server = id("ServerCollider").filter(|&s| s != 0)?;
    (id("ClientCollider")? != server).then_some(server)
}

/// A MonoBehaviour's own serialized fields (the `m_*` base ones left out).
fn own_fields<'v>(v: &'v Value<'_>) -> Vec<&'v str> {
    match v {
        Value::Map(m) => m.keys().map(String::as_str).filter(|k| !k.starts_with("m_")).collect(),
        _ => Vec::new(),
    }
}

/// One GameObject's `TerrainCollisionTrigger` and `EnvironmentVolume`, as far as the walk saw them.
#[derive(Default)]
pub(super) struct TerrainVolume {
    /// The trigger's own `Center`/`Size` (`EnvironmentVolumeTrigger`).
    trigger: Option<(Vec3, Vec3)>,
    /// The GameObject's `EnvironmentVolume` `Center`/`Size`.
    volume: Option<(Vec3, Vec3)>,
    /// A `WaterVisibilityTrigger`'s own `Center`/`Size`.
    water: Option<(Vec3, Vec3)>,
}

impl TerrainVolume {
    /// Notes a MonoBehaviour: `TerrainCollisionTrigger` serializes exactly `Center` and `Size`
    /// (`WaterVisibilityTrigger`, the other `EnvironmentVolumeTrigger`, adds toggles);
    /// `EnvironmentVolume` has `Type` and `NetworkType` beside them.
    pub(super) fn note(&mut self, v: &Value<'_>) {
        let fields = own_fields(v);
        let cs = || (vec3(v.get("Center")), vec3(v.get("Size")));
        if fields == ["Center", "Size"] {
            self.trigger = Some(cs());
        } else if fields.contains(&"NetworkType") && fields.contains(&"Center") && fields.contains(&"Size") {
            self.volume = Some(cs());
        } else if fields.contains(&"togglePhysics") && fields.contains(&"toggleVisuals") {
            self.water = Some(cs());
        }
    }

    /// port: EnvironmentVolumeTrigger.Awake → EnvironmentVolume.UpdateTrigger — the trigger is the
    /// GameObject's first collider (`first`: component id and class), a box taking the volume's
    /// `Center`/`Size`, else a new box; `None` without a `TerrainCollisionTrigger`.
    /// Whether the GameObject has an `EnvironmentVolume` or a `TerrainCollisionTrigger`: either
    /// takes its first collider as a trigger (`creation_order`'s late colliders).
    pub(super) fn takes_trigger(&self) -> bool {
        self.volume.is_some() || self.trigger.is_some()
    }

    pub(super) fn trigger(&self, first: Option<(i64, i32)>) -> Option<IgnoreTrigger> {
        self.placed(self.trigger?, first)
    }

    /// [`Self::trigger`] for a `WaterVisibilityTrigger`, the other `EnvironmentVolumeTrigger`.
    pub(super) fn water_trigger(&self, first: Option<(i64, i32)>) -> Option<IgnoreTrigger> {
        self.placed(self.water?, first)
    }

    fn placed(&self, own: (Vec3, Vec3), first: Option<(i64, i32)>) -> Option<IgnoreTrigger> {
        let (center, size) = self.volume.unwrap_or(own);
        let resized = PartShape::Box { center, size };
        Some(match first {
            Some((comp, CLASS_BOX_COLLIDER)) => IgnoreTrigger::Resized(comp, resized),
            Some((comp, _)) => IgnoreTrigger::Collider(comp),
            None => IgnoreTrigger::Added(resized),
        })
    }
}

/// A `PreventBuildingMonumentTag` (serializes exactly `AttachedMonument` and `autoFindMonument`):
/// its `AttachedMonument` reference, `None` when null.
pub(super) fn monument_tag(v: &Value<'_>) -> Option<Option<AssetRef>> {
    (own_fields(v) == ["AttachedMonument", "autoFindMonument"])
        .then(|| v.get("AttachedMonument").and_then(Value::as_asset_ref))
}

/// A `ColliderInfo`'s `flags`, its only serialized field.
pub(super) fn collider_flags(v: &Value<'_>) -> Option<i32> {
    if own_fields(v) != ["flags"] {
        return None;
    }
    v.get("flags").and_then(Value::as_i64).map(|f| f as i32)
}

/// A destroying component (`destroy`) by its fields and script (`script` resolves `m_Script`,
/// only for the field sets that can match); `None` for any other MonoBehaviour or a disabled one
/// (`Start` never runs).
pub(super) fn destroy_kind(v: &Value<'_>, script: impl FnOnce() -> Option<String>) -> Option<DestroyKind> {
    if v.get("m_Enabled").and_then(Value::as_i64).unwrap_or(1) == 0 {
        return None;
    }
    let fields = own_fields(v);
    let random = fields == ["Probability", "Seed"];
    if !random && !fields.is_empty() {
        return None;
    }
    match script()?.as_str() {
        "RandomDestroy" if random => Some(DestroyKind::Random {
            seed: v.get("Seed").and_then(Value::as_i64)? as u32,
            probability: v.get("Probability").and_then(Value::as_f64)? as f32,
        }),
        "DestroyIfInMonumentNoBuildZone" if !random => Some(DestroyKind::NoBuildZone),
        _ => None,
    }
}

/// A `BaseEntity` script: `BaseNetworkable.prefabID` and `BaseEntity.enableSaving` serialized.
pub(super) fn is_entity(v: &Value<'_>) -> bool {
    v.get("prefabID").is_some() && v.get("enableSaving").is_some()
}

/// A `MonumentInfo`'s `displayPhrase` English (`legacyEnglish`; what `translated` is on a server).
pub(super) fn monument_name(v: &Value<'_>) -> Option<String> {
    v.get("displayPhrase")?
        .get("legacyEnglish")?
        .as_str()
        .map(str::to_owned)
}

/// Which collider a terrain-ignore volume is.
pub(super) enum IgnoreTrigger {
    /// The GameObject's box, resized.
    Resized(i64, PartShape),
    /// The GameObject's collider as it is.
    Collider(i64),
    /// A box added to the GameObject.
    Added(PartShape),
}
