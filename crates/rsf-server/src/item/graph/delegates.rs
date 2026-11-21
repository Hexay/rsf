//! `ItemContainer`'s delegate fields as subscription lists. Graph-internal handlers (item mods,
//! `BubbleUpRadiationChanged`) run in place; an owner entity's handler is queued as
//! `Effect::Hook` for the exact pass.

use super::{ContainerRef, Effect, ItemGraph, ItemRef};

/// A delegate field of `ItemContainer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    CanAcceptItem,
    SlotIsReserved,
    AddedRemoved,
    ContentsChanged,
    AddedToStack,
    RemovedFromStack,
    PreRemove,
    /// `onItemPositionChanged(item, from, to, sourcePlayer)`: `slot` = to, `amount` = from.
    PositionChanged,
    ParentChanged,
    RadiationChanged,
    Dirty,
}

/// Who handles an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handler {
    /// The owner entity's method (StorageContainer.OnItemAddedOrRemoved …): queued.
    External(u64),
    /// `ItemContainer.BubbleUpRadiationChanged` of this container.
    BubbleUpRadiation,
    /// `ItemModContainer.OnItemAddedOrRemoved`.
    ModContainerAddedRemoved,
    /// `ItemModContainerRads`' handlers (which one follows the event).
    Rads,
    /// `ItemModBackpack.CanAcceptItem` for the backpack item.
    AcceptBackpack(ItemRef),
    /// `ItemModContainer.CanAcceptItem` (whitelist) of `itemid`'s mod `mod_index`.
    AcceptWhitelist { itemid: i32, mod_index: usize },
    /// `ItemModContainerArmorSlot.CanAcceptArmorItem`.
    AcceptArmor,
    /// `ItemModBaitContainer.CanAcceptItem`.
    AcceptBait,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sub {
    pub event: Event,
    pub handler: Handler,
}

/// An event's arguments.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Args {
    pub item: Option<ItemRef>,
    pub added: bool,
    pub amount: f32,
    /// `sourcePlayer` / `player` net id (0: null).
    pub player: u64,
    pub slot: i32,
}

impl ItemGraph {
    pub fn has_sub(&self, c: ContainerRef, event: Event) -> bool {
        self.container(c).subs.iter().any(|s| s.event == event)
    }

    /// `Delegate.Combine`.
    pub fn subscribe(&mut self, c: ContainerRef, event: Event, handler: Handler) {
        self.container_mut(c).subs.push(Sub { event, handler });
    }

    /// `Delegate.Remove`: the last matching subscription.
    pub fn unsubscribe(&mut self, c: ContainerRef, event: Event, handler: Handler) {
        let subs = &mut self.container_mut(c).subs;
        if let Some(i) = subs.iter().rposition(|s| s.event == event && s.handler == handler) {
            subs.remove(i);
        }
    }

    /// A plain `field = handler` assignment: replaces every subscription of `event`.
    pub fn assign(&mut self, c: ContainerRef, event: Event, handler: Handler) {
        let subs = &mut self.container_mut(c).subs;
        subs.retain(|s| s.event != event);
        subs.push(Sub { event, handler });
    }

    /// Invoke `c`'s `event` delegate. A `Func<…, bool>` multicast returns its last handler's
    /// answer; `external` is an external handler's answer (exact pass), `None` with no
    /// subscribers.
    pub fn fire(&mut self, c: ContainerRef, event: Event, a: Args, external: bool) -> Option<bool> {
        let subs: Vec<Sub> = self.container(c).subs.iter().filter(|s| s.event == event).copied().collect();
        let mut last = None;
        for s in subs {
            last = Some(match s.handler {
                Handler::External(owner) => {
                    self.effects.push(Effect::Hook { container: c, owner, event, args: a });
                    external
                }
                Handler::BubbleUpRadiation => {
                    if let Some(i) = a.item {
                        self.container_bubble_up_radiation_changed(c, i, a.amount);
                    }
                    true
                }
                Handler::ModContainerAddedRemoved => {
                    if let Some(i) = a.item {
                        self.mod_container_on_item_added_or_removed(i, a.added);
                    }
                    true
                }
                Handler::Rads => {
                    self.rads_handle(c, event, a);
                    true
                }
                Handler::AcceptBackpack(bp) => self.backpack_can_accept_item(bp),
                Handler::AcceptWhitelist { itemid, mod_index } => {
                    a.item.is_some_and(|i| self.mod_container_can_accept_item(itemid, mod_index, i))
                }
                Handler::AcceptArmor => a.item.is_some_and(|i| self.armor_slot_can_accept_armor_item(i)),
                Handler::AcceptBait => a.item.is_some_and(|i| self.bait_container_can_accept_item(i)),
            });
        }
        last
    }
}
