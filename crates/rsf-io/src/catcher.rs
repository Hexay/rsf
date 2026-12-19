//! WaterCatcher (water catchers, oil pumps, monument collectors): a LiquidContainer node whose
//! collect clock runs on `WaterCatcher.CollectWorkQueue`. Climate and the outside test are the
//! host's [`Env`]; oil pumps' rig multiplier and warm-up: [`crate::oil`].

use crate::env::{Climate, Env};
use crate::graph::{Io, IoType, RESERVED3, RESERVED4, RESERVED9, Send};
use crate::liquid::{self, is_liquid, l, lm};
use crate::liquid_env as engine;
use crate::trace::{int, traced};
use crate::fluid;
use crate::workq::Which;

#[derive(Debug, Clone, PartialEq)]
pub struct Catcher {
    /// `TimeUntil nextCollect`'s stored `Time.time`.
    pub next_collect: f32,
    pub override_collect_interval: f32,
    pub conditional_spawning: bool,
    pub do_dripping_flags: bool,
    pub required_powergrid_stage: i32,
    pub item_to_create: Option<String>,
    pub max_item_to_create: f32,
    pub require_outside: bool,
    pub rain_test_position: [f32; 3],
    pub rain_test_size: f32,
    pub lock_inventory: bool,
    /// `collectionRates` (an asset): base, fog, rain, snow, from truth's inlined fields.
    pub rates: [f32; 4],
    /// Oil pumps (`crate::oil`): `requireOilSwitchActive`, `savedOilProductionWarmUp`,
    /// `currentOilRigMultiplier`, and `oilProductionWarmUp` as the TimeUntil's target `Time.time`.
    pub require_oil_switch_active: bool,
    pub saved_oil_production_warm_up: f32,
    pub current_oil_rig_multiplier: f32,
    pub oil_production_warm_up: f32,
    /// A WaterTreatmentWaterCatcher (`crate::treatment`).
    pub treatment: bool,
}

impl Default for Catcher {
    fn default() -> Self {
        Self {
            next_collect: 0.0,
            override_collect_interval: 0.0,
            conditional_spawning: false,
            do_dripping_flags: false,
            required_powergrid_stage: 0,
            item_to_create: Some("water".into()),
            max_item_to_create: 10.0,
            require_outside: true,
            rain_test_position: [0.0, 1.0, 0.0],
            rain_test_size: 1.0,
            lock_inventory: false,
            rates: [0.0; 4],
            require_oil_switch_active: false,
            saved_oil_production_warm_up: -1.0,
            current_oil_rig_multiplier: 0.0,
            oil_production_warm_up: 0.0,
            treatment: false,
        }
    }
}

/// port: WaterCatcher.Load
pub fn load(c: &mut Catcher, generic_float1: f32, from_disk: bool) {
    crate::trace::mark("WaterCatcher.Load");
    if c.require_oil_switch_active && from_disk {
        c.saved_oil_production_warm_up = generic_float1;
    }
}

/// The runtime types ported here.
pub fn is_catcher(ty: &str) -> bool {
    matches!(ty, "WaterCatcher" | "WaterTreatmentWaterCatcher")
}

pub(crate) fn c(io: &Io, id: u64) -> &Catcher {
    l(io, id).catcher.as_ref().unwrap_or_else(|| panic!("{id} is not a WaterCatcher"))
}

pub(crate) fn cm(io: &mut Io, id: u64) -> &mut Catcher {
    lm(io, id).catcher.as_mut().unwrap_or_else(|| panic!("{id} is not a WaterCatcher"))
}

fn interval(c: &Catcher) -> f32 {
    if c.override_collect_interval > 0.0 { c.override_collect_interval } else { 60.0 }
}

/// `nextCollect = interval + Random.Range(0, interval * 0.1)` drawn in `site`; returns
/// `(float)nextCollect` (the TimeUntil read back: target − now, as f32).
pub(crate) fn schedule_collect(io: &mut Io, env: &mut dyn Env, id: u64, site: &'static str) -> f32 {
    let num = interval(c(io, id));
    let r = io.range(env, site, id, 0.0, num * 0.1);
    let t = io.clock.time;
    cm(io, id).next_collect = t + (num + r);
    c(io, id).next_collect - t
}

fn produce_blocked(io: &Io, id: u64) -> bool {
    !io.world.force_enable_conditional_spawning && c(io, id).conditional_spawning && !io.n(id).has(RESERVED3)
}

/// port: WaterCatcher.ServerInit — `AddResource(1)`, the first collect a minute (+ up to 10 %)
/// away, queued, `Reserved4` = needs the powergrid. `restored`: SaveRestore's `Load` follows
/// `Spawn`, so the saved inventory and flags replace AddResource's item.
// its uid (ReturnUID is a no-op) is taken at load: rsf-server `persist::spawn_takes`
pub fn server_init(io: &mut Io, env: &mut dyn Env, id: u64, restored: bool) {
    crate::trace::mark("WaterCatcher.ServerInit");
    if restored {
        add_resource_before_load(io, id);
    } else {
        add_resource(io, id, 1);
    }
    schedule_collect(io, env, id, "WaterCatcher.ServerInit");
    io.work.get(Which::Catcher).add(id);
    let on = c(io, id).required_powergrid_stage > 0;
    io.flags_scope(id, Some(Send::Flags), |io| io.m(id).set(RESERVED4, on));
    if c(io, id).require_oil_switch_active {
        crate::oil::register_receiver(io, id);
    }
    if c(io, id).treatment {
        crate::treatment::server_init(io);
    }
}

/// port: WaterCatcher.WaterCatcherWorkQueue.RunJob — collects once `nextCollect` is due.
pub fn run_job(io: &mut Io, env: &mut dyn Env, id: u64) {
    crate::trace::mark("WaterCatcher.WaterCatcherWorkQueue.RunJob");
    if c(io, id).next_collect - io.clock.time <= 0.0 {
        collect_water(io, env, id);
    }
}

/// port: WaterCatcher.IsFull
pub(crate) fn is_full(io: &Io, id: u64) -> bool {
    crate::trace::mark("WaterCatcher.IsFull");
    let x = l(io, id);
    x.item.as_ref().is_some_and(|i| i.amount >= x.max_stack)
}

/// port: WaterCatcher.hasResource
pub(crate) fn has_resource(io: &Io, id: u64) -> bool {
    crate::trace::mark("WaterCatcher.hasResource");
    l(io, id).item.as_ref().is_some_and(|i| i.amount > 0)
}

/// port: WaterCatcher.CollectWater
pub fn collect_water(io: &mut Io, env: &mut dyn Env, id: u64) {
    if c(io, id).treatment {
        return crate::treatment::collect_water(io, env, id);
    }
    traced(io, "WaterCatcher.CollectWater", Some(id), Vec::new, |io| {
        let p = c(io, id).clone();
        if p.do_dripping_flags {
            let drip = io.n(id).has(RESERVED3) && has_resource(io, id) && l(io, id).push_targets.is_empty();
            io.flags_scope(id, Some(Send::Flags), |io| io.m(id).set(RESERVED9, drip));
        }
        if produce_blocked(io, id) {
            return;
        }
        schedule_collect(io, env, id, "WaterCatcher.CollectWater");
        if is_full(io, id) {
            return;
        }
        let mut num2 = p.rates[0];
        if p.require_outside {
            let pos = io.n(id).pos;
            num2 += engine::climate(io, env, Climate::Fog, pos) * p.rates[1];
            if engine::is_outside(io, env, id, p.rain_test_position, p.rain_test_size, 256.0) {
                num2 += engine::climate(io, env, Climate::Rain, pos) * p.rates[2];
                num2 += engine::climate(io, env, Climate::Snow, pos) * p.rates[3];
            }
        }
        add_resource(io, id, rsf_unity::mathf::ceil_to_int(p.max_item_to_create * num2));
    })
}

/// port: WaterCatcher.AddResource — into the first container downhill with room, else our own;
/// an oil pump waits out its warm-up and scales by the rig multiplier.
pub fn add_resource(io: &mut Io, id: u64, amount: i32) {
    traced(io, "WaterCatcher.AddResource", Some(id), || vec![("iAmount", int(amount))], |io| {
        if produce_blocked(io, id) {
            return;
        }
        let mut amount = amount;
        if c(io, id).require_oil_switch_active {
            if c(io, id).oil_production_warm_up - io.clock.time > 0.0 {
                return;
            }
            amount = rsf_unity::mathf::round_to_int(amount as f32 * c(io, id).current_oil_rig_multiplier);
        }
        let Some(short) = c(io, id).item_to_create.clone() else { return };
        if !io.n(id).outputs.is_empty() {
            let s = io.n(id).outputs[0].clone();
            let to = io.connected(id, 0, false).filter(|&t| s.ty == IoType::Fluidic && fluid::input_type(io, t, s.connected_to_slot) == Some(IoType::Fluidic));
            let mut checked = Vec::new();
            let depth = io.conv.backtracking * 2;
            if let Some(t) = to.and_then(|t| check_push_liquid(io, id, t, &short, depth, &mut checked))
                && l(io, t).item.as_ref().is_none_or(|i| i.short == short)
            {
                let mut num = amount;
                // crude: LimitStack.None, capped to the target's room
                let have = l(io, t).item.as_ref().map_or(0, |i| i.amount);
                if short == crate::crude::CRUDE && have + num > l(io, t).max_stack {
                    num = l(io, t).max_stack - have;
                }
                if num > 0 {
                    liquid::add_item(io, t, &short, num);
                    if c(io, id).lock_inventory {
                        io.host_invokes.push((id, crate::crude::LOCK_ITEM));
                    }
                    return;
                }
            }
        }
        if short == crate::crude::CRUDE {
            let x = l(io, id);
            if let Some(have) = x.item.as_ref().filter(|i| i.short == short).map(|i| i.amount) {
                amount = amount.min(crate::crude::MAX_STACK_SIZE_CRUDE - have).min(x.max_stack - have);
            }
            if amount <= 0 {
                return;
            }
        }
        liquid::add_item(io, id, &short, amount);
        if c(io, id).lock_inventory {
            io.host_invokes.push((id, crate::crude::LOCK_ITEM));
        }
        liquid::update_on_flag(io, id);
    })
}

/// `AddResource(1)` of a SaveRestore spawn, before its `Load`: no wire connected, the inventory
/// empty, so the item lands on the catcher (`OnItemAddedOrRemoved`'s invokes and clocks stay); then
/// `Load`'s saved item, flags and wires replace it.
/// TODO(exact): `produce_blocked` reads the loaded Reserved3, vanilla the prefab's.
fn add_resource_before_load(io: &mut Io, id: u64) {
    let outputs = std::mem::take(&mut io.m(id).outputs);
    let x = lm(io, id);
    let (item, connected, dirty) = (x.item.take(), std::mem::take(&mut x.connected_list), x.dirty);
    let flags = io.n(id).flags;
    add_resource(io, id, 1);
    io.m(id).outputs = outputs;
    io.m(id).flags = flags;
    let x = lm(io, id);
    (x.item, x.connected_list, x.dirty) = (item, connected, dirty);
}

/// port: WaterCatcher.CheckPushLiquid — the deepest liquid container with room down the chain.
fn check_push_liquid(io: &mut Io, me: u64, connected: u64, short: &str, depth: i32, checked: &mut Vec<u64>) -> Option<u64> {
    crate::trace::mark("WaterCatcher.CheckPushLiquid");
    if depth <= 0 {
        return None;
    }
    let bt = io.conv.backtracking;
    if fluid::find_gravity_source(io, connected, bt, true).is_some_and(|(g, p)| !fluid::allow_liquid_passthrough(io, connected, g, p)) || connected == me {
        return None;
    }
    // TODO: prefabID 2150367216 stops the chain (not identified; the node carries no prefab id)
    for k in 0..io.n(connected).outputs.len() {
        let s = io.n(connected).outputs[k].clone();
        let p = fluid::transform_point(io, connected, s.handle);
        let Some(to) = io.connected(connected, k, false) else { continue };
        if to != me && fluid::input_type(io, to, s.connected_to_slot) == Some(IoType::Fluidic) && fluid::allow_liquid_passthrough(io, to, connected, p) && !checked.contains(&to) {
            checked.push(to);
            if let Some(r) = check_push_liquid(io, me, to, short, depth - 1, checked) {
                return Some(r);
            }
        }
    }
    let room = |io: &Io| {
        let x = l(io, connected);
        x.item.as_ref().filter(|i| i.short == short).map_or(0, |i| i.amount) < x.max_stack
    };
    (is_liquid(io, connected) && room(io)).then_some(connected)
}

/// port: WaterCatcher.ToggleProducing(Boolean) — `Reserved3`; an oil pump only with a rig multiplier.
pub fn toggle_producing(io: &mut Io, id: u64, state: bool) {
    crate::trace::mark("WaterCatcher.ToggleProducing");
    if c(io, id).treatment {
        return crate::treatment::toggle_producing(io, id);
    }
    let p = c(io, id);
    let state = io.world.force_enable_conditional_spawning || (state && !(p.require_oil_switch_active && p.current_oil_rig_multiplier <= 0.0));
    io.flags_scope(id, Some(Send::Flags), |io| io.m(id).set(RESERVED3, state));
}

/// port: WaterCatcher.Server_OnPowergridStageChanged — a conditional catcher needing the grid
/// (`RequiresPowergridToProduce`: `Reserved4` and `Powergrid.enabled`) produces from its stage.
pub fn powergrid_stage_changed(io: &mut Io, id: u64, stage: i32) {
    let p = c(io, id);
    if io.n(id).has(RESERVED4) && io.conv.powergrid() && p.conditional_spawning {
        let on = stage >= p.required_powergrid_stage;
        toggle_producing(io, id, on);
    }
}

/// `Server_ShouldConnectToPowergrid`.
pub fn connects_to_powergrid(io: &Io, id: u64) -> bool {
    l(io, id).catcher.as_ref().is_some_and(|c| c.required_powergrid_stage > 0)
}

/// port: WaterCatcher.DoServerDestroy — out of the queue and the oil receivers (then IOEntity's Shutdown).
pub fn do_server_destroy(io: &mut Io, id: u64) {
    io.work.get(Which::Catcher).remove(id);
    if c(io, id).require_oil_switch_active {
        crate::oil::deregister_receiver(io, id);
    }
    if c(io, id).treatment {
        crate::treatment::do_server_destroy(io);
    }
}
