//! Small stateless helpers: `Radiation`, `Underwear.IsFemale`, `TagComponent`, `NPCVendingOrderManifest`,
//! `CaveNetworkGroupLayerOverride`, `RecoilProperties`. Breadth pass: unwired.

use crate::math::{Vec3, mathf, unity};
use crate::rand::unity::UnityRandom;

/// port: Radiation.GetRadiationAfterProtection
#[crate::probe::hit]
pub fn get_radiation_after_protection(radiation_amount: f32, radiation_protection: f32) -> f32 {
    mathf::clamp(radiation_amount - radiation_protection, 0.0, radiation_amount)
}

/// port: Underwear.IsFemale — a draw from `InitState(4332 + userID)`; the global `Random.state`
/// is saved and restored around it, so no stream advances.
#[crate::probe::hit]
pub fn is_female(user_id: u64) -> bool {
    let seed = 4332i64.wrapping_add(user_id as i64) as i32;
    UnityRandom::init_state(seed).range(0.0, 1.0) > 0.5
}

/// `TagComponent.Tag` (a `GameObjectTag` mask).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TagComponent {
    pub tag: i32,
}

impl TagComponent {
    /// port: TagComponent.HasTag
    #[crate::probe::hit]
    pub fn has_tag(&self, tag: i32) -> bool {
        (self.tag & tag) == tag
    }

    /// port: TagComponent.AddTag
    #[crate::probe::hit]
    pub fn add_tag(&mut self, tag: i32) {
        self.tag |= tag;
    }

    /// port: TagComponent.RemoveTag
    #[crate::probe::hit]
    pub fn remove_tag(&mut self, tag: i32) {
        self.tag &= !tag;
    }

    /// port: TagComponent.SetTag
    #[crate::probe::hit]
    pub fn set_tag(&mut self, tag: i32, state: bool) {
        if state { self.add_tag(tag) } else { self.remove_tag(tag) }
    }
}

/// port: TagComponentEx.HasCustomTag — `compare_tag` is `gameObject.CompareTag(strings[tag])`.
#[crate::probe::hit]
pub fn has_custom_tag(compare_tag: bool, component: Option<&TagComponent>, tag: i32) -> bool {
    if compare_tag {
        return true;
    }
    component.is_some_and(|c| c.has_tag(tag))
}

/// port: NPCVendingOrderManifest.GetIndex — orders compare by reference (here: asset id).
#[crate::probe::hit]
pub fn vending_order_index(order_list: &[u32], sample: Option<u32>) -> i32 {
    let Some(sample) = sample else { return -1 };
    order_list.iter().position(|&o| o == sample).map_or(-1, |i| i as i32)
}

/// port: NPCVendingOrderManifest.GetFromIndex — `None` without a list or out of range.
#[crate::probe::hit]
pub fn vending_order_from_index(order_list: Option<&[u32]>, index: i32) -> Option<u32> {
    let list = order_list?;
    if index < 0 || index as usize >= list.len() {
        return None;
    }
    Some(list[index as usize])
}

/// `CaveNetworkGroupLayerOverride`'s statics: enabled overrides (position, `Radius`) and the
/// cached `(position, radius²)` list.
#[derive(Debug, Clone, Default)]
pub struct CaveLayerOverrides {
    pub all: Vec<(Vec3, f32)>,
    is_dirty: bool,
    overrides: Vec<(Vec3, f32)>,
}

impl CaveLayerOverrides {
    /// OnEnable/OnDisable: the set changed.
    pub fn mark_dirty(&mut self) {
        self.is_dirty = true;
    }

    /// port: CaveNetworkGroupLayerOverride.Includes — vanilla never clears `_isDirty`, so once
    /// dirty the list is rebuilt on every call.
    #[crate::probe::hit]
    pub fn includes(&mut self, pos: Vec3) -> bool {
        if self.is_dirty {
            self.overrides.clear();
            for &(p, r) in &self.all {
                self.overrides.push((p, r * r));
            }
        }
        self.overrides.iter().any(|&(p, r2)| {
            let d = unity::sub_v(p.into(), pos.into());
            unity::sqr_magnitude(d) <= r2
        })
    }
}

/// port: RecoilProperties.GetRecoil — `newRecoilOverride` when set, else this.
#[crate::probe::hit]
pub fn get_recoil<T>(this: T, new_recoil_override: Option<T>) -> T {
    new_recoil_override.unwrap_or(this)
}
