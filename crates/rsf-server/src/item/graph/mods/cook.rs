//! Item-created state of ItemModBurnable, ItemModCompostable, ItemModCookable,
//! ItemModFoodSpoiling (+ its work queue's position/refrigeration lookups), ItemModSetFrequency.

use super::super::{ContainerRef, CycleHandler, ItemGraph, ItemRef};
use rsf_proto::generated::protobuf::ItemInstanceData;

#[crate::probe::methods]
impl ItemGraph {
    /// port: ItemModBurnable.OnItemCreated
    #[crate::probe::hit]
    pub fn burnable_on_item_created(&mut self, i: ItemRef, fuel_amount: f32) {
        self.item_mut(i).fuel = fuel_amount;
    }

    /// port: ItemModCompostable.OnItemCreated — `Server.composterUpdateInterval` as `cook_interval`.
    #[crate::probe::hit]
    pub fn compostable_on_item_created(&mut self, i: ItemRef, total_fertilizer: f32) {
        if total_fertilizer > 0.0 {
            self.item_mut(i).cook_time_left = self.composter_update_interval;
            self.cookable_subscribe_cycle_cooking(i);
        }
    }

    /// port: ItemModCookable.OnItemCreated
    #[crate::probe::hit]
    pub fn cookable_on_item_created(&mut self, i: ItemRef, cook_time: f32) {
        self.item_mut(i).cook_time_left = cook_time;
        self.cookable_subscribe_cycle_cooking(i);
    }

    /// port: ItemModCookable.SubscribeCycleCooking — `-=` then `+=`: the handler ends up last.
    #[crate::probe::hit]
    pub fn cookable_subscribe_cycle_cooking(&mut self, i: ItemRef) {
        let subs = &mut self.item_mut(i).on_cycle;
        if let Some(k) = subs.iter().rposition(|h| *h == CycleHandler::Cooking) {
            subs.remove(k);
        }
        subs.push(CycleHandler::Cooking);
    }

    /// port: ItemModFoodSpoiling.OnItemCreated — fresh food gets its full spoil time.
    #[crate::probe::hit]
    pub fn food_spoiling_on_item_created(&mut self, i: ItemRef, total_spoil_time_hours: f32) {
        let it = self.item_mut(i);
        if it.instance_data.is_none() {
            it.instance_data = Some(Box::new(ItemInstanceData {
                data_float: 3600.0 * total_spoil_time_hours,
                ..Default::default()
            }));
        }
        if !self.food_spoil_items.contains(&i) {
            self.food_spoil_items.push(i);
        }
    }

    /// port: ItemModFoodSpoiling.OnRemove
    #[crate::probe::hit]
    pub fn food_spoiling_on_remove(&mut self, i: ItemRef) {
        self.food_spoil_items.retain(|&x| x != i);
    }

    /// port: ItemModSetFrequency.OnItemCreated
    #[crate::probe::hit]
    pub fn set_frequency_on_item_created(&mut self, i: ItemRef, default_frequency: i32) {
        let it = self.item_mut(i);
        if it.instance_data.is_none() {
            it.instance_data = Some(Box::new(ItemInstanceData { data_int: default_frequency, ..Default::default() }));
        }
    }

    fn entity_position(&self, e: u64) -> Option<[f32; 3]> {
        self.entity_ref(e).map(|e| self.entities[&e].position)
    }

    /// port: ItemModFoodSpoiling.FoodSpoilingWorkQueue.CheckItemParent — the owning player, the
    /// parent item's world entity, else up to `depth` more containers.
    #[crate::probe::hit]
    pub fn food_check_item_parent(&self, c: ContainerRef, depth: i32) -> Option<[f32; 3]> {
        let ct = self.container(c);
        if let Some(p) = self.entity_position(ct.player_owner) {
            return Some(p);
        }
        if let Some(w) = ct.parent.and_then(|p| self.item_world_entity(p)) {
            return self.entity_position(w);
        }
        if let Some(gp) = ct.parent.and_then(|p| self.item(p).parent)
            && depth > 0
        {
            return self.food_check_item_parent(gp, depth - 1);
        }
        None
    }

    /// port: ItemModFoodSpoiling.FoodSpoilingWorkQueue.GetWorldPositionForItem
    #[crate::probe::hit]
    pub fn food_world_position_for_item(&self, i: ItemRef) -> Option<[f32; 3]> {
        let p = self.item(i).parent?;
        if let Some(pos) = self.food_check_item_parent(p, 4) {
            return Some(pos);
        }
        let ct = self.container(p);
        self.entity_position(ct.entity_owner).or_else(|| self.entity_position(ct.player_owner))
    }

    /// port: ItemModFoodSpoiling.FoodSpoilingWorkQueue.IsInRefrigeratedContainer —
    /// `(refrigerated, spoilMultiplier)`.
    #[crate::probe::hit]
    pub fn food_is_in_refrigerated_container(&self, i: ItemRef) -> (bool, f32) {
        let owner = self.item(i).parent.and_then(|p| self.entity_ref(self.container(p).entity_owner));
        match owner.and_then(|e| self.entities[&e].spoil_multiplier) {
            Some(m) => (m < 1.0, m),
            None => (false, 1.0),
        }
    }
}
