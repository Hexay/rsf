//! ItemModContainerRads: a container item's radioactivity is the sum of its contents'.

use super::super::delegates::{Args, Event, Handler};
use super::super::item_flags::flag;
use super::super::{ContainerRef, ItemGraph, ItemRef};

const RADS_EVENTS: [Event; 5] =
    [Event::ParentChanged, Event::RadiationChanged, Event::AddedRemoved, Event::AddedToStack, Event::RemovedFromStack];

#[crate::probe::methods]
impl ItemGraph {
    /// port: ItemModContainerRads.OnItemCreated — the base creates the contents, then counts and
    /// subscribes the five handlers.
    #[crate::probe::hit]
    pub fn rads_on_item_created(&mut self, i: ItemRef, m: usize) {
        self.mod_container_on_item_created(i, m);
        let Some(c) = self.item(i).contents else { return };
        self.rads_count(c, false);
        for e in RADS_EVENTS {
            self.subscribe(c, e, Handler::Rads);
        }
    }

    /// port: ItemModContainerRads.OnRemove
    #[crate::probe::hit]
    pub fn rads_on_remove(&mut self, i: ItemRef) {
        let Some(c) = self.item(i).contents else { return };
        for e in RADS_EVENTS {
            self.unsubscribe(c, e, Handler::Rads);
        }
    }

    /// The five subscribed handlers: ParentChanged counts the parent's contents, the rest the
    /// child's container.
    pub fn rads_handle(&mut self, _c: ContainerRef, event: Event, a: Args) {
        match event {
            Event::ParentChanged => self.rads_on_parent_changed(a.item),
            Event::AddedRemoved => self.rads_on_item_added_removed(a.item),
            _ => {
                if let Some(item) = a.item {
                    self.rads_process_from_child(item);
                }
            }
        }
    }

    /// port: ItemModContainerRads.OnParentChanged — also its `OnItemParentChanged` handler
    /// (`parent`).
    #[crate::probe::hit]
    pub fn rads_on_parent_changed(&mut self, item: Option<ItemRef>) {
        // TODO(exact): vanilla null-derefs a null item here.
        if let Some(i) = item {
            self.rads_process_from_parent(i, false);
        }
    }

    /// port: ItemModContainerRads.OnItemAddedRemoved
    #[crate::probe::hit]
    pub fn rads_on_item_added_removed(&mut self, child: Option<ItemRef>) {
        if let Some(c) = child {
            self.rads_process_from_child(c);
        }
    }

    /// port: ItemModContainerRads.ProcessRadCountFromChild
    #[crate::probe::hit]
    pub fn rads_process_from_child(&mut self, child: ItemRef) {
        if let Some(p) = self.item(child).parent {
            self.rads_count(p, false);
        }
    }

    /// port: ItemModContainerRads.ProcessRadCountFromParent
    #[crate::probe::hit]
    pub fn rads_process_from_parent(&mut self, item: ItemRef, skip_event: bool) {
        if let Some(c) = self.item(item).contents {
            self.rads_count(c, skip_event);
        }
    }

    /// port: ItemModContainerRads.CountRads — Σ amount·radioactivity in list order; the parent
    /// item's Radioactive flag follows it and its container hears the change.
    #[crate::probe::hit]
    pub fn rads_count(&mut self, c: ContainerRef, skip_event: bool) {
        let parent = self.container(c).parent;
        if self.container(c).item_list.is_empty() {
            // TODO(exact): a null parent throws in vanilla here.
            let Some(p) = parent else { return };
            self.item_mut(p).radioactivity = 0.0;
            if !skip_event && let Some(pp) = self.item(p).parent {
                self.fire(pp, Event::RadiationChanged, Args { item: Some(p), amount: 0.0, ..Default::default() }, true);
            }
            return;
        }
        let num = self
            .container(c)
            .item_list
            .iter()
            .fold(0.0f32, |n, &i| n + self.item(i).amount as f32 * self.item(i).radioactivity);
        let Some(p) = parent else { return };
        if num > 0.0 {
            if !self.item_has_flag(p, flag::RADIOACTIVE) {
                self.item_set_flag(p, flag::RADIOACTIVE, true);
            }
        } else if self.item_has_flag(p, flag::RADIOACTIVE) {
            self.item_set_flag(p, flag::RADIOACTIVE, false);
        }
        self.item_mut(p).radioactivity = num;
        if !skip_event && let Some(pp) = self.item(p).parent {
            self.fire(pp, Event::RadiationChanged, Args { item: Some(p), amount: num, ..Default::default() }, true);
        }
    }
}
