//! The MonoBehaviours the prefab walk reads, recognised by their serialized fields (the walk does
//! not resolve `m_Script`): `RealmedCollider`, the terrain-ignore volumes and
//! `PreventBuildingMonumentTag`.

use rustmap_assets::object::{AssetRef, Value};

use super::PartShape;
use super::components::{CLASS_BOX_COLLIDER, vec3};
use crate::math::Vec3;

/// port: RealmedCollider.PreProcess (serverside, `tree.simplified_collider` false — the default):
/// the `ServerCollider` is removed and the `ClientCollider` kept. Trees carry one: a simplified
/// capsule fatter than the trunk mesh, which would block hits on the bark.
pub(super) fn realmed_server_collider(v: &Value) -> Option<i64> {
    let id = |k: &str| match v.get(k) {
        Some(Value::Pptr(0, id)) => Some(*id),
        _ => None,
    };
    let server = id("ServerCollider").filter(|&s| s != 0)?;
    (id("ClientCollider")? != server).then_some(server)
}

/// port: RealmedRemove.PreProcess (serverside): the GameObjects (`removedFromServer`, whole
/// subtrees) and components (`removedComponentFromServer`) a server destroys, by path id.
pub(super) fn realmed_remove(v: &Value) -> Option<(Vec<i64>, Vec<i64>)> {
    let fields = own_fields(v);
    if !fields.contains(&"removedFromServer") || !fields.contains(&"removedComponentFromServer") {
        return None;
    }
    let ids = |k: &str| -> Vec<i64> {
        v.get(k)
            .and_then(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(|e| match e {
                Value::Pptr(0, id) if *id != 0 => Some(*id),
                _ => None,
            })
            .collect()
    };
    Some((ids("removedFromServer"), ids("removedComponentFromServer")))
}

/// A MonoBehaviour's own serialized fields (the `m_*` base ones left out).
fn own_fields(v: &Value) -> Vec<&str> {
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
}

impl TerrainVolume {
    /// Notes a MonoBehaviour: `TerrainCollisionTrigger` serializes exactly `Center` and `Size`
    /// (`WaterVisibilityTrigger`, the other `EnvironmentVolumeTrigger`, adds toggles);
    /// `EnvironmentVolume` has `Type` and `NetworkType` beside them.
    pub(super) fn note(&mut self, v: &Value) {
        let fields = own_fields(v);
        let cs = || (vec3(v.get("Center")), vec3(v.get("Size")));
        if fields == ["Center", "Size"] {
            self.trigger = Some(cs());
        } else if fields.contains(&"NetworkType") && fields.contains(&"Center") && fields.contains(&"Size") {
            self.volume = Some(cs());
        }
    }

    /// port: EnvironmentVolumeTrigger.Awake → EnvironmentVolume.UpdateTrigger — the trigger is the
    /// GameObject's first collider (`first`: component id and class), a box taking the volume's
    /// `Center`/`Size`, else a new box; `None` without a `TerrainCollisionTrigger`.
    pub(super) fn trigger(&self, first: Option<(i64, i32)>) -> Option<IgnoreTrigger> {
        let own = self.trigger?;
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
pub(super) fn monument_tag(v: &Value) -> Option<Option<AssetRef>> {
    (own_fields(v) == ["AttachedMonument", "autoFindMonument"])
        .then(|| v.get("AttachedMonument").and_then(Value::as_asset_ref))
}

/// A `MonumentInfo`'s `displayPhrase` English (`legacyEnglish`; what `translated` is on a server).
pub(super) fn monument_name(v: &Value) -> Option<String> {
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
