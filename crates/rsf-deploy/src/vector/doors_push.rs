//! The push-box half of the doors vectors (data/vector-probes/doorpush.toml): the door as those
//! probes record it, and `OnObjects`' inputs from its boxes' contents (graph nodes).

use rsf_vectors::{Node, Vector};
use serde_json::Value;

use crate::doors::push::{Content, ContentKind, PushKind};
use crate::doors::{Door, DoorDef};

pub const FNS: [&str; 4] = ["Door.OnObjects", "Door.EnableVehiclePhysBoxes", "Door.DisableVehiclePhysBox", "Door.StopCheckingForBlockages"];

fn f32_of(n: &Node, k: &str) -> Result<f32, String> {
    let s = n.v.get(k).and_then(Value::as_str).and_then(|s| s.strip_prefix("0x")).ok_or_else(|| format!("{k} not recorded"))?;
    u32::from_str_radix(s, 16).map(f32::from_bits).map_err(|e| format!("{k}: {e}"))
}

fn bool_of(n: &Node, k: &str) -> Result<bool, String> {
    n.v.get(k).and_then(Value::as_bool).ok_or_else(|| format!("{}#{:?}.{k} not recorded", n.ty, n.id))
}

/// The door from a push probe's node (no slot or NPC fields: the defaults).
pub fn door_of(n: &Node) -> Result<Door, String> {
    let def = DoorDef {
        check_phys_boxes_on_open: bool_of(n, "checkPhysBoxesOnOpen")?,
        vehicle_push_boxes: bool_of(n, "HasVehiclePushBoxes")?,
        open_anim_length: f32_of(n, "openAnimLength")?,
        close_anim_length: f32_of(n, "closeAnimLength")?,
        ..DoorDef::default()
    };
    let mut d = Door::new(n.id.ok_or("node id")?, def);
    d.flags = n.v.get("flags").and_then(Value::as_i64).unwrap_or(0) as i32;
    d.anim_open = bool_of(n, "animatorIsOpen")?;
    d.anim_needs_init = false;
    Ok(d)
}

fn uids(n: &Node) -> Vec<u64> {
    let Some(boxes) = n.v.get("vehiclePhysBoxes.*.entityContents").and_then(Value::as_array) else { return Vec::new() };
    let mut v: Vec<u64> = boxes.iter().filter_map(Value::as_array).flatten().filter_map(Value::as_u64).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// `OnObjects`' kind, trigger state and contents. The trigger argument isn't recorded: any active
/// box, the union of the boxes' contents (one box per door in the scenario).
pub fn inputs(v: &Vector, n: &Node) -> Result<(PushKind, bool, Vec<Content>), String> {
    let kind = PushKind::of(&n.ty, bool_of(n, "canReverseOpen")?);
    let d = door_of(n)?;
    if d.def.check_phys_boxes_on_open && !kind.can_reverse_open && !kind.ignore_blockage_dot_check {
        return Err("dot check reads the boxes' and blocker's transforms (engine)".into());
    }
    let active = n.v.get("vehiclePhysBoxes.*.isActiveAndEnabled").and_then(Value::as_array).is_some_and(|a| a.iter().any(|x| x.as_bool() == Some(true)));
    let parent = n.v.get("parentEntity.uid").and_then(Value::as_u64).unwrap_or(0);
    let contents = uids(n)
        .into_iter()
        .map(|id| {
            let c = v.pre.node(id).ok_or_else(|| format!("content #{id} not recorded"))?;
            let kind = if let Some(b) = c.v.get("BlocksDoors").and_then(Value::as_bool) {
                ContentKind::Mountable { blocks_doors: b }
            } else if c.v.get("Vehicle.BlocksDoors").is_some_and(|x| !x.is_null()) || c.ty.starts_with("VehicleModule") {
                ContentKind::Module { vehicle_blocks_doors: c.v.get("Vehicle.BlocksDoors").and_then(Value::as_bool) }
            } else if c.ty == "BoatBuildingBlock" {
                ContentKind::BoatBuildingBlock
            } else {
                ContentKind::Other
            };
            Ok(Content { kind, valid: !c.v.get("IsDestroyed").and_then(Value::as_bool).unwrap_or(false), is_self_or_parent: id == d.id || id == parent, blocker_pos: [0.0; 3] })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((kind, active, contents))
}

/// The boxes' fields after a toggle: every box set; off also empties them (`OnDisable`).
pub fn toggled(n: &Node, on: bool) -> [(String, Value); 2] {
    let count = n.v.get("vehiclePhysBoxes.*.isActiveAndEnabled").and_then(Value::as_array).map_or(0, Vec::len);
    let contents = if on { n.v.get("vehiclePhysBoxes.*.entityContents").cloned().unwrap_or(Value::Null) } else { Value::from(vec![Value::Null; count]) };
    [("vehiclePhysBoxes.*.isActiveAndEnabled".into(), Value::from(vec![on; count])), ("vehiclePhysBoxes.*.entityContents".into(), contents)]
}
