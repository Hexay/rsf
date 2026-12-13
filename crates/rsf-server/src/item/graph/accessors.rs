//! Event `add_`/`remove_` accessors and the empty `ItemMod` base virtuals.

use super::delegates::{Event, Handler};
use super::{ContainerRef, CycleHandler, Effect, ItemGraph, ItemRef};

/// `ItemMod`'s base virtuals: no-ops (`Passes` = true). Subclass overrides dispatch in `mods`.
pub mod item_mod_base {
    use super::*;

    /// port: ItemMod.OnChanged
    #[crate::probe::hit]
    pub fn on_changed(_g: &mut ItemGraph, _i: ItemRef) {}

    /// port: ItemMod.OnParentChanged
    #[crate::probe::hit]
    pub fn on_parent_changed(_g: &mut ItemGraph, _i: ItemRef) {}

    /// port: ItemMod.OnItemCreated
    #[crate::probe::hit]
    pub fn on_item_created(_g: &mut ItemGraph, _i: ItemRef) {}

    /// port: ItemMod.OnVirginItem
    #[crate::probe::hit]
    pub fn on_virgin_item(_g: &mut ItemGraph, _i: ItemRef, _player: u64) {}

    /// port: ItemMod.OnRemove
    #[crate::probe::hit]
    pub fn on_remove(_g: &mut ItemGraph, _i: ItemRef) {}

    /// port: ItemMod.Passes
    #[crate::probe::hit]
    pub fn passes(_g: &ItemGraph, _i: ItemRef) -> bool {
        true
    }

    /// port: ItemMod.OnMovedToWorld
    #[crate::probe::hit]
    pub fn on_moved_to_world(_g: &mut ItemGraph, _i: ItemRef) {}

    /// port: ItemMod.CollectedForCrafting
    #[crate::probe::hit]
    pub fn collected_for_crafting(_g: &mut ItemGraph, _i: ItemRef, _crafter: u64) {}

    /// port: ItemMod.ServerCommand
    #[crate::probe::hit]
    pub fn server_command(_g: &mut ItemGraph, _i: ItemRef, _command: &str, _player: u64) {}
}

/// port: ItemModSign.get_ShouldAutoCreateEntity — signs create their entity on placement.
#[crate::probe::hit]
pub fn item_mod_sign_should_auto_create_entity() -> bool {
    false
}

/// port: ItemModProjectile.ServerProjectileHitEntity — every non-null projectile mod in order.
/// `mods` = the `ItemModProjectileMod[]` prefab ids (`None` = a null slot).
#[crate::probe::hit]
pub fn item_mod_projectile_server_hit_entity(g: &mut ItemGraph, mods: Option<&[Option<u32>]>, hit_entity: u64) {
    for &m in mods.unwrap_or_default().iter().flatten() {
        // TODO(exact): ItemModProjectileMod subclasses (radiation, spawn, …) are not ported.
        g.effects.push(Effect::Log(format!("ItemModProjectileMod {m}.ServerProjectileHitEntity({hit_entity})")));
    }
}

#[crate::probe::methods]
impl ItemGraph {
    /// port: Item.add_onCycle — `Delegate.Combine`.
    #[crate::probe::hit]
    pub fn item_add_on_cycle(&mut self, i: ItemRef, h: CycleHandler) {
        self.item_mut(i).on_cycle.push(h);
    }

    /// port: Item.remove_onCycle — `Delegate.Remove`: the last equal handler.
    #[crate::probe::hit]
    pub fn item_remove_on_cycle(&mut self, i: ItemRef, h: CycleHandler) {
        let subs = &mut self.item_mut(i).on_cycle;
        if let Some(k) = subs.iter().rposition(|x| *x == h) {
            subs.remove(k);
        }
    }

    /// port: Item.add_OnDirty — handlers are external; only their count is kept.
    #[crate::probe::hit]
    pub fn item_add_on_dirty(&mut self, i: ItemRef) {
        self.item_mut(i).on_dirty += 1;
    }

    /// port: Item.remove_OnDirty
    #[crate::probe::hit]
    pub fn item_remove_on_dirty(&mut self, i: ItemRef) {
        let d = &mut self.item_mut(i).on_dirty;
        *d = d.saturating_sub(1);
    }

    /// port: ItemContainer.add_onDirty — `owner`'s handler.
    #[crate::probe::hit]
    pub fn container_add_on_dirty(&mut self, c: ContainerRef, owner: u64) {
        self.subscribe(c, Event::Dirty, Handler::External(owner));
    }

    /// port: ItemContainer.remove_onDirty
    #[crate::probe::hit]
    pub fn container_remove_on_dirty(&mut self, c: ContainerRef, owner: u64) {
        self.unsubscribe(c, Event::Dirty, Handler::External(owner));
    }
}
