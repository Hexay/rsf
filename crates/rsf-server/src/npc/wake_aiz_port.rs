//! `WakeAIZ` tick-rate control and grid filters (live tick: npc/brain/sleep.rs,
//! npc/entity_zones.rs). Breadth pass: unwired.

/// `WakeAIZ`'s `tickWakeAIZ` invoke as the host schedules it.
pub trait WakeAizInvokes {
    fn is_invoking_tick(&self) -> bool;
    fn cancel_tick(&mut self);
    /// `InvokeRandomized(tickWakeAIZ, delay, rate, random)`
    fn invoke_randomized_tick(&mut self, delay: f32, rate: f32, random: f32);
    /// `InvokeRepeating(tickWakeAIZ, delay, rate)`
    fn invoke_repeating_tick(&mut self, delay: f32, rate: f32);
}

/// port: WakeAIZ.get_TimeBetweenTicksInactiveZone
#[crate::probe::hit]
pub fn time_between_ticks_inactive_zone() -> f32 {
    0.15
}

/// port: WakeAIZ.get_TimeBetweenTicksActiveZone — a tenth of `sleepDelaySeconds`.
#[crate::probe::hit]
pub fn time_between_ticks_active_zone(sleep_delay_seconds: f32) -> f32 {
    sleep_delay_seconds * 0.1
}

/// port: WakeAIZ.SetTickRate — fast: randomized at the inactive rate (±25 %); slow: repeating at the active rate.
#[crate::probe::hit]
pub fn set_tick_rate(host: &mut dyn WakeAizInvokes, is_fast: bool, sleep_delay_seconds: f32) {
    if host.is_invoking_tick() {
        host.cancel_tick();
    }
    if is_fast {
        let t = time_between_ticks_inactive_zone();
        host.invoke_randomized_tick(t, t, t * 0.25);
    } else {
        let t = time_between_ticks_active_zone(sleep_delay_seconds);
        host.invoke_repeating_tick(t, t);
    }
}

/// port: WakeAIZ.Dirty — back to fast ticking if the tick stopped.
#[crate::probe::hit]
pub fn dirty(host: &mut dyn WakeAizInvokes, sleep_delay_seconds: f32) {
    if !host.is_invoking_tick() {
        set_tick_rate(host, true, sleep_delay_seconds);
    }
}

/// port: WakeAIZ.FilterIgnorenNPC — the grid query ignores NPCs.
#[crate::probe::hit]
pub fn filter_ignore_npc(is_npc: bool) -> bool {
    is_npc
}

/// port: WakeAIZ.FilterNonNPCInTrigger — box or sphere containment (`BoxCheck` / `SphereCheck`).
#[crate::probe::hit]
pub fn filter_non_npc_in_trigger(is_box: bool, box_check: impl FnOnce() -> bool, sphere_check: impl FnOnce() -> bool) -> bool {
    if is_box { box_check() } else { sphere_check() }
}
