//! The `TriggerParent` volumes of components.json (tools/truth `ParentDump`), in prefab space:
//! what parents players to moving entities (`crate::parent`).

use serde_json::Value;

use rsf_physics::{Obb, Quat, Vec3};

use super::vehicle_parts::{num, quat, vec3};
use crate::entity::hierarchy_port::axis;

/// `TriggerParent` and the subclasses that change its rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    /// `TriggerParentEnclosed`: the entity's trigger (or pivot) point must be inside the padded box.
    Enclosed,
    /// `TriggerParentDelayedExit`: leaving waits up to 1 s while `ShouldParent` still holds.
    DelayedExit,
    /// `TriggerParentElevator` (an Enclosed one).
    Elevator,
    /// `TriggerParentExclusion`: what is inside is parented by no trigger. Never a parent itself.
    Exclusion,
}

/// The mesh trigger of a skin that stands under its host at `at`: its collider in the skin's space.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinMesh {
    pub skin: u32,
    pub center: Vec3,
    /// `sharedMesh.bounds.size`
    pub size: Vec3,
    pub rotation: Quat,
    pub at: (Vec3, Quat),
}

/// A trigger collider's `bounds.size.y` under an upright host.
pub fn upright_height(center: Vec3, size: Vec3, rotation: Quat) -> f32 {
    Obb { center, rotation, half: size * 0.5 }.axes().iter().zip([size.x, size.y, size.z]).map(|(a, s)| (a.y * s).abs()).sum()
}

/// One parenting trigger with its collider as a box (a mesh collider: its mesh's bounds, posed).
#[derive(Debug, Clone, PartialEq)]
pub struct ParentTrigger {
    pub kind: Kind,
    /// Its transform path in the prefab.
    pub path: String,
    /// `TriggerBase.interestLayers`.
    pub interest_layers: i32,
    pub center: Vec3,
    pub size: Vec3,
    pub rotation: Quat,
    /// A mesh collider's unscaled `sharedMesh.bounds.size`, by which `parent::checks::shape` finds its hull.
    /// `None` from an older dump, whose box above is empty.
    pub mesh: Option<Vec3>,
    /// A player boat's trigger with a mesh: whose prefab holds it.
    pub under: Option<SkinMesh>,
    /// `TriggerParent.triggerHeight`: the collider's world `bounds.size.y`.
    /// TODO(exact): vanilla takes it in Awake, at the spawn pitch and roll; this is the upright host's
    pub height: f32,
    /// `TriggerParentExclusion.IgnoreIfOnLadder`.
    pub ignore_if_on_ladder: bool,
    /// `TriggerParentEnclosed.Padding`.
    pub padding: f32,
    /// `TriggerParentEnclosed.intersectionMode == PivotPoint` (else `TriggerPoint`).
    pub pivot_point: bool,
    pub parent_mounted_players: bool,
    pub parent_sleepers: bool,
    pub parent_swimmers: bool,
    pub override_other_triggers: bool,
    pub check_for_obj_under_feet: bool,
    pub do_clipping_check: bool,
    /// `doExpensivePlayerClippingChecks`
    pub expensive_clipping: bool,
    /// `TriggerMovementMask` and `EntityMovementMask` as `BaseEntity.Axis` bits: 0 re-checks every frame.
    pub trigger_mask: i32,
    pub entity_mask: i32,
    /// `TriggerParentElevator.IgnoreParentEntityColliders`.
    pub ignore_entity_colliders: bool,
    /// `associatedMountable`'s transform path, when set.
    pub associated_mountable: Option<String>,
}

impl ParentTrigger {
    /// Whether the trigger tests the enclosed box (`TriggerParentEnclosed.IsInside`).
    pub fn enclosed(&self) -> bool {
        matches!(self.kind, Kind::Enclosed | Kind::Elevator)
    }
}

fn flag(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(default)
}

/// `TriggerMode` as the dump wrote it: its name or its value.
fn pivot_mode(v: Option<&Value>) -> bool {
    match v {
        Some(Value::String(s)) => s == "PivotPoint",
        Some(Value::Number(n)) => n.as_i64() == Some(1),
        _ => false,
    }
}

/// A `BaseEntity.Axis` as the dump writes it, its name; absent on an exclusion, which nothing re-checks.
fn axes(v: Option<&Value>) -> i32 {
    let name = v.and_then(Value::as_str).unwrap_or("XYZ");
    [('X', axis::X), ('Y', axis::Y), ('Z', axis::Z)].iter().filter(|(c, _)| name.contains(*c)).map(|(_, bit)| bit).sum()
}

/// `None` for a type that is not a `TriggerParent` or a trigger without a collider.
pub fn parse(c: &Value) -> Option<ParentTrigger> {
    let kind = match c.get("$type").and_then(Value::as_str)? {
        "TriggerParent" => Kind::Plain,
        "TriggerParentEnclosed" => Kind::Enclosed,
        "TriggerParentDelayedExit" => Kind::DelayedExit,
        "TriggerParentElevator" => Kind::Elevator,
        "TriggerParentExclusion" => Kind::Exclusion,
        _ => return None,
    };
    let col = c.get("$colliders").and_then(Value::as_array)?.first()?;
    let scale = vec3(col.get("lossyScale")).unwrap_or(rsf_physics::v3(1.0, 1.0, 1.0));
    let mesh = vec3(col.get("meshSize"));
    let (center, size, rotation) = match (col.get("$type").and_then(Value::as_str), mesh) {
        (Some("BoxCollider"), _) => (vec3(col.get("center"))?, vec3(col.get("size"))?.mul_elem(scale), quat(col.get("rotation"))),
        (_, Some(mesh)) => (vec3(col.get("meshCenter"))?, mesh.mul_elem(scale), quat(col.get("rotation"))),
        _ => (vec3(col.get("boundsCenter"))?, vec3(col.get("boundsSize"))?, Quat::IDENTITY),
    };
    Some(ParentTrigger {
        kind,
        path: c.get("$path").and_then(Value::as_str).unwrap_or_default().to_owned(),
        interest_layers: c.get("$interestLayers").and_then(Value::as_i64).unwrap_or(0) as i32,
        center,
        size,
        rotation,
        mesh,
        under: None,
        height: upright_height(center, size, rotation),
        ignore_if_on_ladder: flag(c, "IgnoreIfOnLadder", false),
        padding: num(c, "Padding").unwrap_or(0.0),
        pivot_point: pivot_mode(c.get("intersectionMode")),
        parent_mounted_players: flag(c, "parentMountedPlayers", false),
        parent_sleepers: flag(c, "parentSleepers", true),
        parent_swimmers: flag(c, "parentSwimmers", false),
        override_other_triggers: flag(c, "overrideOtherTriggers", false),
        check_for_obj_under_feet: flag(c, "checkForObjUnderFeet", false),
        do_clipping_check: flag(c, "doClippingCheck", false),
        expensive_clipping: flag(c, "doExpensivePlayerClippingChecks", false),
        trigger_mask: axes(c.get("TriggerMovementMask")),
        entity_mask: axes(c.get("EntityMovementMask")),
        ignore_entity_colliders: kind == Kind::Elevator && flag(c, "IgnoreParentEntityColliders", false),
        associated_mountable: c.get("$associatedMountable").and_then(Value::as_str).map(str::to_owned),
    })
}
