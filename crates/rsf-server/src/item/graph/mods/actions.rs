//! Mods that run other mods' actions: ItemModActionChange, ItemModActionContainerChange,
//! ItemModCycle; and the simple actions ItemModSwitchFlag, ItemModSound.

use super::super::{CycleHandler, Effect, ItemGraph, ItemRef};
use super::ItemModKind;

#[crate::probe::methods]
impl ItemGraph {
    fn run_actions(&mut self, i: ItemRef, actions: &[usize]) {
        if !self.item(i).is_server {
            return;
        }
        let owner = self.item_owner_player(i).unwrap_or(0);
        for &a in actions {
            if self.mod_can_do_action(i, a, owner) {
                self.mod_do_action(i, a, owner);
            }
        }
    }

    /// port: ItemModActionChange.OnChanged
    #[crate::probe::hit]
    pub fn action_change_on_changed(&mut self, i: ItemRef, actions: &[usize]) {
        self.run_actions(i, actions);
    }

    /// port: ItemModActionContainerChange.OnParentChanged
    #[crate::probe::hit]
    pub fn action_container_change_on_parent_changed(&mut self, i: ItemRef, actions: &[usize]) {
        self.run_actions(i, actions);
    }

    /// port: ItemModCycle.OnItemCreated — subscribes the closure with `timeTaken = timerStart`.
    #[crate::probe::hit]
    pub fn cycle_on_item_created(&mut self, i: ItemRef, m: usize, timer_start: f32) {
        self.item_mut(i).on_cycle.push(CycleHandler::Cycle { mod_index: m, time_taken: timer_start });
    }

    /// `ItemModCycle.OnItemCreated`'s closure, the `k`th `onCycle` subscriber of `i`.
    pub fn cycle_closure(&mut self, i: ItemRef, k: usize, delta: f32) {
        let CycleHandler::Cycle { mod_index: m, time_taken } = self.item(i).on_cycle[k] else { return };
        let ItemModKind::Cycle { only_advance_timer_when_pass: only, time_between_cycles, .. } = *self.mod_kind(i, m) else {
            return;
        };
        if only && !self.cycle_can_cycle(i, m) {
            return;
        }
        let mut t = time_taken + delta;
        if t >= time_between_cycles {
            t = 0.0;
            if only || self.cycle_can_cycle(i, m) {
                self.set_cycle_time(i, k, t);
                self.cycle_custom_cycle(i, m, delta);
                return;
            }
        }
        self.set_cycle_time(i, k, t);
    }

    fn set_cycle_time(&mut self, i: ItemRef, k: usize, t: f32) {
        if let Some(CycleHandler::Cycle { time_taken, .. }) = self.item_mut(i).on_cycle.get_mut(k) {
            *time_taken = t;
        }
    }

    fn cycle_actions(&self, i: ItemRef, m: usize) -> Vec<usize> {
        match self.mod_kind(i, m) {
            ItemModKind::Cycle { actions, .. } => actions.clone(),
            _ => Vec::new(),
        }
    }

    /// port: ItemModCycle.CanCycle
    #[crate::probe::hit]
    pub fn cycle_can_cycle(&self, i: ItemRef, m: usize) -> bool {
        let owner = self.item_owner_player(i).unwrap_or(0);
        self.cycle_actions(i, m).into_iter().all(|a| self.mod_can_do_action(i, a, owner))
    }

    /// port: ItemModCycle.CustomCycle
    #[crate::probe::hit]
    pub fn cycle_custom_cycle(&mut self, i: ItemRef, m: usize, _delta: f32) {
        let owner = self.item_owner_player(i).unwrap_or(0);
        for a in self.cycle_actions(i, m) {
            self.mod_do_action(i, a, owner);
        }
    }

    /// port: ItemModSwitchFlag.DoAction
    #[crate::probe::hit]
    pub fn switch_flag_do_action(&mut self, i: ItemRef, flag: i32, state: bool) {
        if self.item(i).amount >= 1 && self.item_has_flag(i, flag) != state {
            self.item_set_flag(i, flag, state);
            self.item_mark_dirty(i);
        }
    }

    /// port: ItemModSound.OnParentChanged — on attaching to a weapon (category 0) a real player
    /// owns, the effect on that player.
    #[crate::probe::hit]
    pub fn sound_on_parent_changed(&mut self, i: ItemRef, effect: &str, action_type: i32) {
        if self.loading_save || action_type != 0 {
            return;
        }
        let Some(parent) = self.item_parent_item(i).filter(|&p| self.def(p).category == 0) else { return };
        let Some(root) = self.item_root_container(parent) else { return };
        if let Some(p) = self.container_owner_player(root)
            && !self.entities[&p].player.is_some_and(|s| s.npc)
        {
            self.effects.push(Effect::RunEffect { prefab: effect.into(), entity: p });
        }
    }
}
