//! `ItemMod.Passes` overrides (ItemModCondition*) and `ItemMod.CanDoAction`.

use super::super::{ItemGraph, ItemRef};
use super::ItemModKind;

#[crate::probe::methods]
impl ItemGraph {
    /// `Passes` of a mod kind; the base returns true.
    pub fn condition_passes(&self, i: ItemRef, kind: &ItemModKind) -> bool {
        match *kind {
            ItemModKind::ConditionHasCondition { condition_target, condition_fraction_target, less_than } => {
                self.has_condition_passes(i, condition_target, condition_fraction_target, less_than)
            }
            ItemModKind::ConditionHasContents { item_def, required_state } => {
                self.has_contents_passes(i, item_def, required_state)
            }
            ItemModKind::ConditionHasFlag { flag, required_state } => self.item_has_flag(i, flag) == required_state,
            ItemModKind::ConditionInWater { required_state } => self.in_water_passes(i, required_state),
            ItemModKind::ConditionIsSleeping { required_state } => self.is_sleeping_passes(i, required_state),
            _ => true,
        }
    }

    /// port: ItemModConditionHasCondition.Passes
    #[crate::probe::hit]
    pub fn has_condition_passes(&self, i: ItemRef, target: f32, fraction_target: f32, less_than: bool) -> bool {
        if !self.item_has_condition(i) {
            return false;
        }
        if fraction_target > 0.0 {
            let n = self.item_condition_normalized(i);
            if less_than || n <= fraction_target || n.is_nan() || fraction_target.is_nan() {
                return less_than && n < fraction_target;
            }
            return true;
        }
        let c = self.item(i).condition;
        if less_than || c < target || c.is_nan() || target.is_nan() {
            return less_than && c < target;
        }
        true
    }

    /// port: ItemModConditionHasContents.Passes
    #[crate::probe::hit]
    pub fn has_contents_passes(&self, i: ItemRef, item_def: Option<i32>, required: bool) -> bool {
        let Some(c) = self.item(i).contents else { return !required };
        let list = &self.container(c).item_list;
        if list.is_empty() {
            return !required;
        }
        if let Some(d) = item_def
            && !list.iter().any(|&x| self.item(x).itemid == d)
        {
            return !required;
        }
        required
    }

    /// port: ItemModConditionHasFlag.Passes
    #[crate::probe::hit]
    pub fn has_flag_passes(&self, i: ItemRef, flag: i32, required: bool) -> bool {
        self.item_has_flag(i, flag) == required
    }

    /// port: ItemModConditionInWater.Passes
    #[crate::probe::hit]
    pub fn in_water_passes(&self, i: ItemRef, required: bool) -> bool {
        self.owner_state(i).is_some_and(|p| p.head_underwater == required)
    }

    /// port: ItemModConditionIsSleeping.Passes
    #[crate::probe::hit]
    pub fn is_sleeping_passes(&self, i: ItemRef, required: bool) -> bool {
        self.owner_state(i).is_some_and(|p| p.sleeping == required)
    }

    /// The owner player's state (`GetOwnerPlayer`).
    pub fn owner_state(&self, i: ItemRef) -> Option<super::super::PlayerState> {
        self.item_owner_player(i).and_then(|p| self.entities[&p].player)
    }

    /// port: ItemMod.CanDoAction — every sibling mod `Passes`. TODO(exact): subclass overrides
    /// (ItemModConsume …) are not dispatched.
    #[crate::probe::hit]
    pub fn mod_can_do_action(&self, i: ItemRef, m: usize, _player: u64) -> bool {
        self.mod_siblings(i, m).into_iter().all(|s| self.mod_passes(i, s))
    }
}
