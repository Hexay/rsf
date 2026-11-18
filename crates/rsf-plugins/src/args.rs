//! An entity hook's arguments and answer (`PluginHost::entity_hook`).

use crate::abi::HookItem;
use crate::outbox::Effects;
use crate::world::EntityInfo;

/// A damage hook's `HitInfo`; plugins may scale `damage` in place.
pub struct Hit<'a> {
    /// `damageTypes.types`, indexed by `Rust.DamageType`.
    pub damage: &'a mut [f32],
    pub position: [f32; 3],
    pub bone: u32,
    pub weapon_prefab: u32,
}

/// An entity hook's arguments beyond the entity (`abi::HookAbi` says which hook reads what).
#[derive(Default)]
pub struct Args<'a> {
    pub other: Option<EntityInfo>,
    pub third: Option<EntityInfo>,
    pub hit: Option<Hit<'a>>,
    pub item: Option<&'a mut HookItem>,
    /// Changed in place by plugins (OnCollectiblePickup's `itemList`).
    pub items: &'a mut [HookItem],
    pub flag: i32,
    pub prefab: u32,
    pub position: [f32; 3],
    pub value: u64,
    pub value2: u64,
    pub ints: [i32; 3],
    pub text: &'a str,
    pub bytes: &'a [u8],
    /// In place of `bytes`: proto bytes the plugin may replace (OnInventoryNetworkUpdate).
    pub buffer: Option<&'a mut Vec<u8>>,
}

/// An entity hook's answer: `handled` = a plugin returned non-null; `value` = its `bool`, if
/// that is what it returned.
pub struct HookOut {
    pub handled: bool,
    pub value: Option<bool>,
    pub fx: Effects,
    /// The slots after the call: hooks that answer in them (OnPlayerRespawn).
    pub position: [f32; 3],
    pub ints: [i32; 3],
    pub id: u64,
}
