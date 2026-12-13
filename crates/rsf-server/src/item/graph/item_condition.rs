//! `Item` condition properties.

use super::{ItemGraph, ItemRef};

#[crate::probe::methods]
impl ItemGraph {
    /// port: Item.get_hasCondition
    #[crate::probe::hit]
    pub fn item_has_condition(&self, i: ItemRef) -> bool {
        let c = self.def(i).condition;
        c.enabled && c.max > 0.0
    }

    /// port: Item.get_condition
    #[crate::probe::hit]
    pub fn item_condition(&self, i: ItemRef) -> f32 {
        self.item(i).condition
    }

    /// port: Item.set_condition — clamped to `[0, maxCondition]`; dirty (server) when the
    /// unclamped value's ceiling differs from the old value's.
    #[crate::probe::hit]
    pub fn item_set_condition(&mut self, i: ItemRef, value: f32) {
        let it = self.item_mut(i);
        let f = it.condition;
        it.condition = super::mathf_clamp(value, 0.0, it.max_condition);
        if it.is_server && value.ceil() != f.ceil() {
            self.item_mark_dirty(i);
        }
    }

    /// port: Item.get_maxCondition
    #[crate::probe::hit]
    pub fn item_max_condition(&self, i: ItemRef) -> f32 {
        self.item(i).max_condition
    }

    /// port: Item.set_maxCondition — clamped to `[0, info.condition.max]`; dirty on the server.
    #[crate::probe::hit]
    pub fn item_set_max_condition(&mut self, i: ItemRef, value: f32) {
        let max = self.def(i).condition.max;
        let it = self.item_mut(i);
        it.max_condition = super::mathf_clamp(value, 0.0, max);
        if it.is_server {
            self.item_mark_dirty(i);
        }
    }

    /// port: Item.get_conditionNormalized
    #[crate::probe::hit]
    pub fn item_condition_normalized(&self, i: ItemRef) -> f32 {
        if !self.item_has_condition(i) {
            return 1.0;
        }
        self.item(i).condition / self.item(i).max_condition
    }
}
