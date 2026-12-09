//! WaterPurifier / PoweredWaterPurifier: a LiquidContainer turning its dirty water into
//! `freshWater` in its storage child (`purifiedWaterStorage`, another LiquidContainer the host
//! links: [`link_storage`]). The campfire one cooks on its oven's FireMod slot ([`cook`]); the
//! powered one converts every `ConvertInterval` while powered.

use crate::graph::{Io, RESERVED1, RESERVED8, Send};
use rsf_unity::cast::MonoClamp;
use crate::liquid::{self, l, lm};
use crate::trace::{flag, traced};

#[derive(Debug, Clone, PartialEq)]
pub struct Purifier {
    pub fresh_water: String,
    pub water_to_process_per_minute: i32,
    pub fresh_water_ratio: i32,
    pub stop_when_output_full: bool,
    pub storage: Option<u64>,
    pub dirty_water_processed: f32,
    pub pending_fresh_water: f32,
    /// PoweredWaterPurifier's `ConvertInterval` and `PowerDrain`.
    pub powered: Option<(f32, i32)>,
}

impl Default for Purifier {
    fn default() -> Self {
        Self {
            fresh_water: "water".into(),
            water_to_process_per_minute: 120,
            fresh_water_ratio: 4,
            stop_when_output_full: false,
            storage: None,
            dirty_water_processed: 0.0,
            pending_fresh_water: 0.0,
            powered: None,
        }
    }
}

/// PoweredWaterPurifier's `ConvertWater` invoke.
pub const CONVERT_WATER: &str = "ConvertWater";
/// WaterPurifier's `CheckCoolDown` invoke.
pub const CHECK_COOL_DOWN: &str = "CheckCoolDown";
/// The host runs it (the parent oven's On): [`check_cool_down`].
pub const CHECK_COOL_DOWN_METHOD: &str = "WaterPurifier.CheckCoolDown";

fn p(io: &Io, id: u64) -> &Purifier {
    l(io, id).purifier.as_ref().unwrap_or_else(|| panic!("{id} is not a WaterPurifier"))
}

fn pm(io: &mut Io, id: u64) -> &mut Purifier {
    lm(io, id).purifier.as_mut().unwrap_or_else(|| panic!("{id} is not a WaterPurifier"))
}

/// `purifiedWaterStorage` = `storage`, `SetConnectedTo(this)`.
pub fn link_storage(io: &mut Io, id: u64, storage: u64) {
    pm(io, id).storage = Some(storage);
    if io.nodes.contains_key(&storage) && liquid::is_liquid(io, storage) {
        liquid::set_connected_to(io, storage, id);
    }
}

/// The storage child while it is in the graph.
fn storage(io: &Io, id: u64) -> Option<u64> {
    p(io, id).storage.filter(|s| io.nodes.get(s).is_some_and(|n| !n.destroyed && liquid::is_liquid(io, *s)))
}

/// port: WaterPurifier.HasDirtyWater
pub fn has_dirty_water(io: &Io, id: u64) -> bool {
    slot0_amount(io, id) > 0
}

/// `inventory.GetSlot(0).amount` (0 when empty); vanilla reads the slot, not GetLiquidCount.
fn slot0_amount(io: &Io, id: u64) -> i32 {
    liquid::get_liquid_item(io, id).map_or(0, |i| i.amount)
}

/// port: WaterPurifier.ConvertWater
pub fn convert_water(io: &mut Io, id: u64, time_cooked: f32) {
    traced(io, "WaterPurifier.ConvertWater", Some(id), || vec![("timeCooked", crate::trace::float(time_cooked))], |io| {
        let Some(s) = storage(io, id) else { return };
        let out = l(io, s).item.clone();
        let max = l(io, s).max_stack;
        let x = p(io, id).clone();
        if x.stop_when_output_full && out.as_ref().is_some_and(|i| i.amount >= max) {
            return;
        }
        let mut num = time_cooked * (x.water_to_process_per_minute as f32 / 60.0);
        if let Some(i) = &out {
            num = num.min((max - i.amount).max(0) as f32 * x.fresh_water_ratio as f32);
        }
        pm(io, id).dirty_water_processed += num;
        let processed = p(io, id).dirty_water_processed;
        if processed >= 1.0 {
            let n = rsf_unity::mathf::floor_to_int(processed).min(slot0_amount(io, id));
            num = n as f32;
            use_item(io, id, n);
            pm(io, id).dirty_water_processed -= n as f32;
            io.sends.push((id, Send::Update));
        }
        pm(io, id).pending_fresh_water += num / x.fresh_water_ratio as f32;
        let pending = p(io, id).pending_fresh_water;
        if pending < 1.0 {
            return;
        }
        let n = rsf_unity::mathf::floor_to_int(pending);
        pm(io, id).pending_fresh_water -= n as f32;
        match out {
            // vanilla removes another liquid, then adds to the removed item: the storage ends empty
            Some(i) if i.short != x.fresh_water => liquid::remove_item(io, s),
            Some(_) => {
                let y = lm(io, s);
                if let Some(i) = y.item.as_mut() {
                    i.amount = (i.amount + n).mono_clamp(0, y.max_stack);
                }
                y.dirty = true;
            }
            None if liquid::accepts(io, s, &x.fresh_water, n) => liquid::add_item(io, s, &x.fresh_water, n),
            None => {}
        }
        io.sends.push((s, Send::Update));
    })
}

/// `Item.UseItem(n)` on slot 0.
fn use_item(io: &mut Io, id: u64, n: i32) {
    let x = lm(io, id);
    let Some(i) = x.item.as_mut() else { return };
    i.amount -= n;
    x.dirty = true;
    if i.amount <= 0 {
        i.amount = 0;
        liquid::remove_item(io, id);
    }
}

/// port: PoweredWaterPurifier.ConvertWater — one `ConvertInterval` of work, then the remainder
/// is dropped.
pub fn convert_water_invoke(io: &mut Io, id: u64) {
    traced(io, "PoweredWaterPurifier.ConvertWater", Some(id), Vec::new, |io| {
        if has_dirty_water(io, id) {
            let t = p(io, id).powered.map_or(5.0, |(t, _)| t);
            convert_water(io, id, t);
            pm(io, id).dirty_water_processed = 0.0;
        }
    })
}

fn start_converting(io: &mut Io, id: u64) {
    if !io.is_invoking(id, CONVERT_WATER) {
        let t = p(io, id).powered.map_or(5.0, |(t, _)| t);
        io.invoke_randomized(id, CONVERT_WATER, t, t, t * 0.1);
    }
}

/// port: PoweredWaterPurifier.OnItemAddedOrRemoved (after LiquidContainer's)
pub fn on_item_added_or_removed(io: &mut Io, id: u64, added: bool) {
    traced(io, "PoweredWaterPurifier.OnItemAddedOrRemoved", Some(id), || vec![("added", flag(added))], |io| {
        if crate::liquid::has_liquid_item(io, id) {
            if io.n(id).has(RESERVED8) {
                start_converting(io, id);
            }
        } else if io.is_invoking(id, CONVERT_WATER) {
            io.cancel_invoke(id, CONVERT_WATER);
        }
    })
}

/// port: PoweredWaterPurifier.OnFlagsChanged — converting while powered; the storage mirrors
/// Reserved8.
pub fn on_flags_changed(io: &mut Io, id: u64, old: i32) {
    let next = io.n(id).flags;
    let args = || vec![("old", crate::trace::int(old)), ("next", crate::trace::int(next))];
    traced(io, "PoweredWaterPurifier.OnFlagsChanged", Some(id), args, |io| {
        let on = next & RESERVED8 != 0;
        if (old & RESERVED8 != 0) != on {
            if on {
                start_converting(io, id);
            } else if io.is_invoking(id, CONVERT_WATER) {
                io.cancel_invoke(id, CONVERT_WATER);
            }
        }
        if let Some(s) = storage(io, id) {
            io.flags_scope(s, Some(Send::Update), |io| io.m(s).set(RESERVED8, on));
        }
    })
}

/// port: WaterPurifier.Cook — the oven's FireMod slot, `timeCooked` seconds: boiling (Reserved1,
/// a `CheckCoolDown` every 2 s) while it has dirty water.
pub fn cook(io: &mut Io, id: u64, time_cooked: f32) {
    traced(io, "WaterPurifier.Cook", Some(id), || vec![("timeCooked", crate::trace::float(time_cooked))], |io| {
        if storage(io, id).is_none() {
            return;
        }
        let dirty = has_dirty_water(io, id);
        if !io.n(id).has(RESERVED1) && dirty {
            io.invoke_repeating(id, CHECK_COOL_DOWN, 2.0, 2.0);
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED1, true));
        }
        if io.n(id).has(RESERVED1) && dirty {
            convert_water(io, id, time_cooked);
        }
    })
}

/// port: WaterPurifier.CheckCoolDown — `fire_on`: the parent oven is On.
pub fn check_cool_down(io: &mut Io, id: u64, fire_on: bool) {
    traced(io, "WaterPurifier.CheckCoolDown", Some(id), Vec::new, |io| {
        if !fire_on || !has_dirty_water(io, id) {
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED1, false));
            io.cancel_invoke(id, CHECK_COOL_DOWN);
        }
    })
}
