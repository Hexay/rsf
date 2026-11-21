//! `WorldConfig.IsPrefabAllowed`, `WorldPositionGenerator`'s element rect and slope check, and
//! `WorldItem`'s init/networking invokes. Breadth pass: unwired.

use rsf_physics::Vec3;

/// port: WorldConfig.IsPrefabAllowed — any blacklist substring denies; a non-empty whitelist
/// then needs a substring match.
#[crate::probe::hit]
pub fn is_prefab_allowed(name: &str, blacklist: &[String], whitelist: &[String]) -> bool {
    if blacklist.iter().any(|b| name.contains(b.as_str())) {
        return false;
    }
    whitelist.is_empty() || whitelist.iter().any(|w| name.contains(w.as_str()))
}

/// A Unity `Rect`: x, y (= world z), width, height.
pub type Rect = (f32, f32, f32, f32);

/// port: WorldPositionGenerator.GetElementRect — the quadtree element's cell over `_origin`/`_area`.
#[crate::probe::hit]
pub fn get_element_rect(origin: Vec3, area: Vec3, depth: i32, coords: (i32, i32)) -> Rect {
    let num = 1i32.wrapping_shl(depth as u32);
    let num2 = 1.0 / num as f32;
    let (vx, vy) = (coords.0 as f32 * num2, coords.1 as f32 * num2);
    (origin.x + vx * area.x, origin.z + vy * area.z, area.x * num2, area.z * num2)
}

/// port: WorldPositionGenerator.SlopeCheck — `factor` zeroed above `MaxSlopeDegrees`.
#[crate::probe::hit]
pub fn slope_check(slope: f32, max_slope_degrees: f32, factor: &mut f32) {
    if slope > max_slope_degrees {
        *factor = 0.0;
    }
}

/// `WorldItem._isInvokingSendItemUpdate`.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SendItemUpdatePending(pub bool);

/// port: WorldItem.DoItemNetworking — `Invoke(SendItemUpdate, 0.1)` once until it runs; true
/// when it schedules.
#[crate::probe::hit]
pub fn do_item_networking(pending: &mut SendItemUpdatePending) -> bool {
    if pending.0 {
        return false;
    }
    pending.0 = true;
    true
}

/// port: WorldItem.ServerInit — with an item, `BroadcastMessage("OnItemChanged", item)` (true).
#[crate::probe::hit]
pub fn world_item_server_init(has_item: bool) -> bool {
    has_item
}
