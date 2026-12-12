//! RespawnableLootFridge over its `loot::fridge::Fridge` state and prefab settings, its
//! `actionRefreshLoot` invoke (the action as [`H::Str`] of its name), and `Random.Range` at the
//! running body's site.

use rsf_emit::unbound;

use super::{EcsCx, H};
use crate::emit::traits::*;
use crate::loot::fridge::{self, ELAPSED, Fridge, Settings};

impl EcsCx<'_> {
    fn fridge<T>(&self, this: H, f: impl FnOnce(&Fridge) -> T) -> T {
        let e = self.e(this);
        fridge::settings(&self.world, e).unwrap_or_else(|| unbound(&format!("fridge state of {this:?}")));
        f(&fridge::state(&self.world, e))
    }

    fn fridge_set(&mut self, this: H, f: impl FnOnce(&mut Fridge)) {
        let e = self.e(this);
        fridge::settings(&self.world, e).unwrap_or_else(|| unbound(&format!("fridge state of {this:?}")));
        fridge::update(&mut self.world, e, f);
    }

    fn fridge_settings<T>(&self, this: H, f: impl FnOnce(&Settings) -> T) -> T {
        f(&fridge::settings(&self.world, self.e(this)).unwrap_or_else(|| unbound(&format!("fridge settings of {this:?}"))))
    }

    /// `this`'s entity when `action` is its `actionRefreshLoot`.
    fn refresh_loot_of(&self, this: H, action: H) -> bevy_ecs::prelude::Entity {
        if action != H::Str(ELAPSED) {
            unbound(&format!("invoke of {action:?}"));
        }
        let e = self.e(this);
        fridge::settings(&self.world, e).unwrap_or_else(|| unbound("actionRefreshLoot off a fridge"));
        e
    }
}

impl T_RespawnableLootFridge for EcsCx<'_> {
    T_RespawnableLootFridge_generated!();
    fn RespawnableLootFridge__AdvanceRefreshCycle(&mut self, this: H, full_spawn: bool) {
        let e = self.e(this);
        fridge::advance_refresh_cycle(&mut self.world, e, full_spawn);
    }

    fn RespawnableLootFridge__CancelLootRefreshCountdown(&mut self, this: H) {
        let e = self.e(this);
        fridge::cancel_countdown(&mut self.world, e);
    }

    fn RespawnableLootFridge__StartLootRefreshCountdown(&mut self, this: H, countdown_length: Option<f32>) {
        let e = self.e(this);
        fridge::start_countdown(&mut self.world, e, countdown_length);
    }

    fn RespawnableLootFridge__get_FullRefreshInterval(&mut self, this: H) -> i32 {
        self.fridge_settings(this, Settings::interval)
    }

    fn RespawnableLootFridge__get_shouldRefreshContents(&mut self, this: H) -> bool {
        self.fridge(this, Fridge::refreshes)
    }

    fn RespawnableLootFridge__get_actionRefreshLoot(&mut self, _this: H) -> H {
        H::Str(ELAPSED)
    }

    fn RespawnableLootFridge__FirstLooterId(&mut self, this: H) -> u64 {
        self.fridge(this, |f| f.first_looter)
    }

    fn set_RespawnableLootFridge__FirstLooterId(&mut self, this: H, v: u64) {
        self.fridge_set(this, |f| f.first_looter = v);
    }

    fn RespawnableLootFridge__openedSinceFullSpawn(&mut self, this: H) -> bool {
        self.fridge(this, |f| f.opened_since_full)
    }

    fn set_RespawnableLootFridge__openedSinceFullSpawn(&mut self, this: H, v: bool) {
        self.fridge_set(this, |f| f.opened_since_full = v);
    }

    fn RespawnableLootFridge__refreshesUntilFullSpawn(&mut self, this: H) -> i32 {
        self.fridge(this, |f| f.refreshes_until_full)
    }

    fn set_RespawnableLootFridge__refreshesUntilFullSpawn(&mut self, this: H, v: i32) {
        self.fridge_set(this, |f| f.refreshes_until_full = v);
    }

    fn RespawnableLootFridge__minSecondsBetweenRefresh(&mut self, this: H) -> f32 {
        self.fridge(this, |f| f.min)
    }

    fn set_RespawnableLootFridge__minSecondsBetweenRefresh(&mut self, this: H, v: f32) {
        self.fridge_set(this, |f| f.min = v);
    }

    fn RespawnableLootFridge__maxSecondsBetweenRefresh(&mut self, this: H) -> f32 {
        self.fridge(this, |f| f.max)
    }

    fn set_RespawnableLootFridge__maxSecondsBetweenRefresh(&mut self, this: H, v: f32) {
        self.fridge_set(this, |f| f.max = v);
    }

    fn RespawnableLootFridge__timeAtLootCountdownStarted(&mut self, this: H) -> f32 {
        self.fridge(this, |f| f.started)
    }

    fn set_RespawnableLootFridge__timeAtLootCountdownStarted(&mut self, this: H, v: f32) {
        self.fridge_set(this, |f| f.started = v);
    }

    fn RespawnableLootFridge__currentLootCountdownLength(&mut self, this: H) -> f32 {
        self.fridge(this, |f| f.length)
    }

    fn set_RespawnableLootFridge__currentLootCountdownLength(&mut self, this: H, v: f32) {
        self.fridge_set(this, |f| f.length = v);
    }

    /// Ours keeps no flag: the countdown's invoke is it.
    fn RespawnableLootFridge__isLootCountdownRunning(&mut self, this: H) -> bool {
        let e = self.e(this);
        crate::loot::refresh::running(&self.world, e).is_some()
    }

    fn set_RespawnableLootFridge__isLootCountdownRunning(&mut self, this: H, v: bool) {
        if self.RespawnableLootFridge__isLootCountdownRunning(this) != v {
            unbound("isLootCountdownRunning apart from its invoke");
        }
    }

    fn RespawnableLootFridge__initialLootSpawn(&mut self, this: H) -> bool {
        self.fridge_settings(this, |s| s.initial)
    }

    fn RespawnableLootFridge__blockPlayerItemInput(&mut self, this: H) -> bool {
        self.fridge_settings(this, |s| s.block_input)
    }

    fn RespawnableLootFridge__requiresPowerToOpen(&mut self, this: H) -> bool {
        self.fridge_settings(this, |s| s.requires_power)
    }

    fn RespawnableLootFridge__isRestoringFromSave(&mut self, _this: H) -> bool {
        self.world.contains_resource::<crate::stability::LoadingSave>()
    }
}

impl T_FacepunchBehaviour for EcsCx<'_> {
    fn FacepunchBehaviour__Invoke__System_Action_System_Single(&mut self, this: H, action: H, time: f32) {
        let e = self.refresh_loot_of(this, action);
        fridge::invoke_refresh_loot(&mut self.world, e, time);
    }

    fn FacepunchBehaviour__IsInvoking(&mut self, this: H, action: H) -> bool {
        let e = self.refresh_loot_of(this, action);
        crate::loot::refresh::running(&self.world, e).is_some()
    }

    fn FacepunchBehaviour__CancelInvoke(&mut self, this: H, action: H) {
        let e = self.refresh_loot_of(this, action);
        fridge::cancel_refresh_loot(&mut self.world, e);
    }
}

impl T_UnityEngine_Random for EcsCx<'_> {
    /// Gotcha: the hand port's site label must be its vanilla method's, or the streams misalign.
    fn UnityEngine_Random__Range__System_Single_System_Single(&mut self, min: f32, max: f32) -> f32 {
        if self.site.is_empty() {
            unbound("Random.Range outside an emitted body");
        }
        crate::rand::range(&mut self.world, self.site, min, max)
    }
}
