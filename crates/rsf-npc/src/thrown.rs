//! `NPCPlayer.TryUseThrownWeapon`: the 10 s per-NPC cooldown, the 2–20 m and visibility gates
//! before the engine's throw coroutine (`UseThrownWeapon`: equip, 1.5 s wind-up, `ServerThrow`).

use rsf_ai::math::{distance, V3};

/// `NPCPlayer.lastThrowTime`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Thrower {
    pub last_throw_time: f32,
}

pub trait ThrowHost {
    /// `Time.time`.
    fn time(&self) -> f32;
    /// The owner's `transform.position` / `CenterPoint()`.
    fn position(&mut self) -> V3;
    fn center_point(&mut self) -> V3;
    fn target_position(&mut self, target: u64) -> V3;
    /// `FindThrownWeapon()`: the first belt item whose held entity is a `ThrownWeapon` (its uid).
    fn find_thrown_weapon(&mut self) -> Option<u64>;
    /// `BaseEntity.IsVisible(from, to)` (mask 1218519041, unbounded).
    fn is_visible(&mut self, from: V3, to: V3) -> bool;
    /// `UseThrownWeapon(item, target)`: equip it and start `DoThrow`; false = not a ThrownWeapon.
    fn use_thrown_weapon(&mut self, item: u64, target: u64) -> bool;
    fn is_scarecrow(&self) -> bool;
    /// `ScarecrowNPC.NextBeanCanAllowedTime = Time.time + Halloween.scarecrow_throw_beancan_global_delay`.
    fn delay_next_bean_can(&mut self, now: f32);
}

impl Thrower {
    /// port: NPCPlayer.HasThrownItemCooldown
    pub fn has_cooldown(&self, now: f32) -> bool {
        f64::from(now) - f64::from(self.last_throw_time) < 10.0
    }

    /// port: NPCPlayer.TryUseThrownWeapon(BaseEntity,float)
    /// The `BaseEntity` overload: finds the item (none found also starts the cooldown).
    pub fn try_use(&mut self, h: &mut dyn ThrowHost, target: u64, attack_rate: f32) -> bool {
        if self.has_cooldown(h.time()) {
            return false;
        }
        let Some(item) = h.find_thrown_weapon() else {
            self.last_throw_time = h.time();
            return false;
        };
        self.try_use_item(h, item, target, attack_rate)
    }

    /// port: NPCPlayer.TryUseThrownWeapon(Item,BaseEntity,float)
    /// The `Item` overload (`attackRate` is unused in vanilla).
    pub fn try_use_item(&mut self, h: &mut dyn ThrowHost, item: u64, target: u64, _attack_rate: f32) -> bool {
        if self.has_cooldown(h.time()) {
            return false;
        }
        let at = h.target_position(target);
        let d = distance(at, h.position());
        if d <= 2.0 || d >= 20.0 {
            return false;
        }
        let from = h.center_point();
        if !h.is_visible(from, at) {
            return false;
        }
        if !h.use_thrown_weapon(item, target) {
            return false;
        }
        let now = h.time();
        if h.is_scarecrow() {
            h.delay_next_bean_can(now);
        }
        self.last_throw_time = now;
        true
    }
}
