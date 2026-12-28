//! One server frame of IO: `ServerMgr.Update`'s work queues (battery discharge, solar panels,
//! water catchers), `IOEntity.ProcessQueue`, the water wheels' queue, then the IO entities'
//! invokes (`InvokeHandler.LateUpdate`). Budgets are wall time in vanilla; each queue here runs to
//! the end (vanilla's behaviour under RSF_DETERMINISM).

use crate::env::Env;
use crate::graph::{Clock, Io};
use crate::kind::Kind;
use crate::workq::{Which, run_list};
use crate::{base, battery, biofuel, catcher, detector, doors, gates, gearbox, kinetic, lights, liquid, monument, pump, solar, sprinkler, switches, wheel, windmill};

// gotcha: the closures pin `dyn Env`'s object lifetime; the bare fn items don't coerce
#[allow(clippy::redundant_closure)]
pub fn frame(io: &mut Io, env: &mut dyn Env, clock: Clock) {
    io.clock = clock;
    // TODO: ItemManager.DoRemoves' place in vanilla's frame (here: before the work queues)
    crate::liquid::do_removes(io);
    crate::biofuel_process::do_removes(io);
    run_list(io, env, Which::Discharge, |io, _, id| battery::discharge_run_job(io, id));
    run_list(io, env, Which::Solar, |io, env, id| solar::run_job(io, env, id));
    run_list(io, env, Which::Catcher, |io, env, id| catcher::run_job(io, env, id));
    base::process_queue(io);
    run_list(io, env, Which::Wheel, |io, env, id| wheel::run_job(io, env, id));
}

/// A restored live snapshot's energies as the live server had them. A save keeps flags but not
/// `currentEnergy`, so the roots' first push after a load would be a change everywhere and redo
/// flags live vanilla had settled otherwise (PuzzleReset's `ResetIOState` clears On without an
/// input change). Roots push until quiet; flags, timing, invokes, queues, RNG and sends go back,
/// less `Init`'s root push (the live server made it at its boot; here it only re-sent flags).
pub fn settle(io: &mut Io) {
    let before = io.nodes.clone();
    let (invokes, queues, rng, clock) = (io.invokes.clone(), io.queues.clone(), io.rng, io.clock);
    let roots: Vec<u64> = io.nodes.iter().filter(|(_, n)| n.kind.is_root()).map(|(&id, _)| id).collect();
    for &id in &roots {
        base::mark_dirty_force_update_outputs(io, id);
    }
    for _ in 0..64 {
        if io.queues.iter().all(|q| q.is_empty()) {
            break;
        }
        // past every responsetime gate
        io.clock.realtime += 1.0;
        io.clock.frame += 1;
        base::process_queue(io);
    }
    for (id, n) in io.nodes.iter_mut() {
        let Some(b) = before.get(id) else { continue };
        n.flags = b.flags;
        n.last_update_time = b.last_update_time;
        n.last_update_blocked_frame = b.last_update_blocked_frame;
        n.changed_count = b.changed_count;
        n.last_change_time = b.last_change_time;
    }
    (io.invokes, io.queues, io.rng, io.clock) = (invokes, queues, rng, clock);
    io.sends.clear();
    for id in roots {
        io.cancel_invoke(id, "MarkDirtyForceUpdateOutputs");
    }
}

/// `InvokeHandler.LateUpdate` for the IO entities' actions (`jitter`: [`Io::tick_invokes`]).
pub fn late_update(io: &mut Io, clock: Clock, jitter: Option<crate::invoke::Jitter>) {
    io.clock = clock;
    io.tick_invokes(&mut run_invoke, jitter);
}

/// An IO invoke's vanilla `Type.Method` (the census keys its jitter by it).
pub fn method(name: &str) -> &'static str {
    match name {
        "AddCharge" => "ElectricBattery.AddCharge",
        "TickUsage" => "ElectricBattery.TickUsage",
        DECAY => DECAY_TICK,
        windmill::WIND_UPDATE => WIND_UPDATE,
        detector::UPDATE_PASSTHROUGH => UPDATE_PASSTHROUGH,
        pump::CREATE_WATER => CREATE_WATER,
        sprinkler::DO_SPLASH => DO_SPLASH,
        liquid::PUSH_LIQUID => "LiquidContainer.PushLiquidThroughOutputs",
        biofuel::PROCESS_FOOD => "BiofuelGenerator.ProcessFood",
        crate::spooky::SEND_PLAY_SOUND => crate::spooky::SEND_PLAY_SOUND,
        crate::strobe::SELF_DAMAGE => "StrobeLight.SelfDamage",
        crate::purifier::CONVERT_WATER => "PoweredWaterPurifier.ConvertWater",
        crate::laser::VISIBILITY_CHECK => crate::laser::VISIBILITY_CHECK,
        crate::fog::CHECK_TRIGGER => crate::fog::CHECK_TRIGGER,
        crate::tesla::DISCHARGE => crate::tesla::DISCHARGE,
        crate::purifier::CHECK_COOL_DOWN => crate::purifier::CHECK_COOL_DOWN_METHOD,
        crate::well::STOP_PUMP => "WaterWell.StopPump",
        crate::well::PRODUCE => "WaterWell.Produce",
        crate::well::TAP_OFF => "WaterWell.TapOff",
        crate::crafter::CHECK_CRAFT => crate::crafter::CHECK_CRAFT,
        crate::conveyor::SCHEDULE_MOVE => "IndustrialConveyor.ScheduleMove",
        crate::hopper::QUEUE_SCAN => crate::hopper::QUEUE_SCAN_METHOD,
        crate::oil::UPDATE_OIL_WARM_UP_FLAG => "WaterCatcher.UpdateOilWarmUpFlag",
        crate::oil::CLEAR_WATER_MOVED_FLAG => "WaterCatcher.ClearWaterMovedFlag",
        _ => "",
    }
}

/// An invoked action by its vanilla method name.
pub fn run_invoke(io: &mut Io, id: u64, name: &str) {
    if crate::device::virt::run_invoke(io, id, name) {
        return;
    }
    match name {
        "MarkDirtyForceUpdateOutputs" => base::mark_dirty_force_update_outputs(io, id),
        "UnBusy" => switches::switch_unbusy(io, id),
        // IndustrialConveyor's invoke has the same name (below)
        switches::SMART_UNBUSY if io.n(id).ty == "SmartSwitch" => switches::switch_unbusy(io, id),
        "AdvanceTime" => switches::timer_advance(io, id),
        "AddCharge" => battery::add_charge(io, id),
        "TickUsage" => battery::tick_usage(io, id),
        gates::UPDATE_FLAGS_DELAYED => gates::xor_update_flags(io, id, true),
        monument::UNPOWER_TIME => monument::press_unpower_time(io, id),
        monument::UNPRESS => monument::press_unpress(io, id),
        crate::storage_monitor::RESET_SWITCH => crate::storage_monitor::reset_switch(io, id),
        crate::fog::START_FOGGING => crate::fog::start_fogging(io, id),
        crate::fog::ENABLE_FOG_FIELD => crate::fog::enable_fog_field(io, id),
        crate::fog::DISABLE_NOZZLE => crate::fog::disable_nozzle(io, id),
        crate::fog::FINISH_FOGGING => crate::fog::finish_fogging(io, id),
        crate::neon::SWITCH_TO_NEXT_FRAME => crate::neon::switch_to_next_frame(io, id),
        crate::oil::UPDATE_OIL_WARM_UP_FLAG => crate::oil::update_oil_warm_up_flag(io, id),
        crate::oil::CLEAR_WATER_MOVED_FLAG => crate::oil::clear_water_moved_flag(io, id),
        "SetOff" => monument::dummy_set_on(io, id, false),
        "SetOnline" => crate::turret::set_is_online(io, id, true),
        "GrantCard" => monument::card_reader_grant_card(io, id),
        "CancelAccess" => monument::card_reader_cancel_access(io, id),
        "FailCard" => monument::card_reader_fail_card(io, id),
        "<DoAction>b__0" => {
            if let Kind::DoorManipulator(d) = &io.n(id).kind {
                let a = d.power_action;
                doors::do_action(io, id, a);
            }
        }
        "DoDelayedAction" => {
            if let Kind::CustomDoor(c) = &io.n(id).kind {
                let a = c.delayed_action;
                doors::custom_do_action(io, id, a);
            }
        }
        lights::RESET_RECENTLY_HIT => lights::reset_recently_hit(io, id),
        kinetic::SERVER_UPDATE => kinetic::server_update(io, id),
        kinetic::POWERED => kinetic::powered(io, id),
        kinetic::STOPPED_ROTATING_CHECK => kinetic::stopped_rotating_check(io, id),
        kinetic::ROTATE_PROGRESS => io.host_invokes.push((id, kinetic::ROTATE_CHECK)),
        gearbox::DECAY_MAX_POWER_OUTPUT => gearbox::decay_max_power_output(io, id),
        gearbox::TICK_DESTROY => gearbox::tick_destroy_passthrough_item(io, id),
        crate::tank::TICK_WATER_PRESSURE => crate::tank::tick_water_pressure(io, id),
        liquid::UPDATE_DRAIN_AMOUNT => crate::liquid_drain::update_drain_amount(io, id),
        liquid::DEDUCT_FUEL => crate::liquid_drain::deduct_fuel(io, id),
        liquid::UPDATE_PUSH_TARGETS => crate::liquid_push::update_push_liquid_targets(io, id),
        liquid::PUSH_LIQUID => crate::liquid_push::push_liquid_through_outputs(io, id),
        biofuel::PROCESS_FOOD => crate::biofuel_process::process_food_invoke(io, id),
        biofuel::UPDATE_STIR_CHARGE => crate::biofuel_process::update_stir_charge(io, id),
        crate::igniter::IGNITE_IN_RANGE => io.host_invokes.push((id, crate::igniter::IGNITE_IN_RANGE)),
        crate::spooky::SEND_PLAY_SOUND => io.host_invokes.push((id, crate::spooky::SEND_PLAY_SOUND)),
        crate::spooky::DELAYED_OFF => crate::spooky::delayed_off(io, id),
        crate::pad::UNPOWER_TIME => crate::pad::unpower_time(io, id),
        crate::fluid_switch::DELAYED_SEND_CHANGED => crate::fluid_switch::delayed_send_changed(io, id),
        crate::clock::STOP_RINGING => crate::clock::stop_ringing(io, id),
        crate::strobe::SELF_DAMAGE => io.host_invokes.push((id, crate::strobe::SELF_DAMAGE)),
        crate::life::FORCE_PUZZLE_RESET => io.host_invokes.push((id, crate::life::FORCE_PUZZLE_RESET)),
        crate::life::WATCH_FOR_DISCONNECTS => io.host_invokes.push((id, crate::life::WATCH_FOR_DISCONNECTS)),
        crate::garage::FINISH_DESTROYING_CHASSIS => io.host_invokes.push((id, crate::garage::FINISH_DESTROYING_CHASSIS)),
        crate::garage::MOVE_LIFT_UP => io.host_invokes.push((id, crate::garage::MOVE_LIFT_UP)),
        crate::garage::MOVE_LIFT_DOWN => io.host_invokes.push((id, crate::garage::MOVE_LIFT_DOWN)),
        crate::crafter::CHECK_CRAFT => io.host_invokes.push((id, crate::crafter::CHECK_CRAFT)),
        crate::crafter::COMPLETE_CRAFT => io.host_invokes.push((id, crate::crafter::COMPLETE_CRAFT)),
        crate::crafter::UNBUSY => crate::crafter::unbusy(io, id),
        crate::conveyor::SCHEDULE_MOVE => io.host_invokes.push((id, crate::conveyor::SCHEDULE_MOVE)),
        crate::hopper::QUEUE_SCAN => io.host_invokes.push((id, crate::hopper::QUEUE_SCAN)),
        crate::conveyor::UNBUSY => crate::conveyor::unbusy(io, id),
        crate::adaptor::ADD_TO_QUEUE => io.host_invokes.push((id, crate::adaptor::ADD_TO_QUEUE)),
        crate::tesla::DISCHARGE => io.host_invokes.push((id, crate::tesla::DISCHARGE)),
        crate::well::STOP_PUMP => crate::well::stop_pump(io, id),
        crate::well::PRODUCE => crate::well::produce(io, id),
        crate::well::TAP_OFF => crate::well::tap_off(io, id),
        crate::purifier::CONVERT_WATER => crate::purifier::convert_water_invoke(io, id),
        crate::purifier::CHECK_COOL_DOWN => io.host_invokes.push((id, crate::purifier::CHECK_COOL_DOWN_METHOD)),
        DECAY => io.host_invokes.push((id, DECAY_TICK)),
        windmill::WIND_UPDATE => io.host_invokes.push((id, WIND_UPDATE)),
        detector::UPDATE_PASSTHROUGH => io.host_invokes.push((id, UPDATE_PASSTHROUGH)),
        pump::CREATE_WATER => io.host_invokes.push((id, CREATE_WATER)),
        sprinkler::DO_SPLASH => io.host_invokes.push((id, DO_SPLASH)),
        crate::laser::VISIBILITY_CHECK => io.host_invokes.push((id, crate::laser::VISIBILITY_CHECK)),
        crate::fog::CHECK_TRIGGER => io.host_invokes.push((id, crate::fog::CHECK_TRIGGER)),
        _ => debug_assert!(false, "unknown IO invoke {name}"),
    }
}

/// Host invokes that ask the engine: the host runs them with its [`Env`] ([`run_host_invoke`]).
pub const DECAY_TICK: &str = "ItemBasedFlowRestrictor.TickPassthroughItemDecay";
pub const WIND_UPDATE: &str = "ElectricWindmill.WindUpdate";
pub const UPDATE_PASSTHROUGH: &str = "HBHFSensor.UpdatePassthroughAmount";
pub const CREATE_WATER: &str = "WaterPump.CreateWater";
pub const DO_SPLASH: &str = "Sprinkler.DoSplash";

/// Runs a host invoke that needs the engine; false for one that isn't the graph's.
pub fn run_host_invoke(io: &mut Io, env: &mut dyn Env, id: u64, method: &str) -> bool {
    match method {
        WIND_UPDATE => windmill::wind_update(io, env, id),
        UPDATE_PASSTHROUGH => detector::update_passthrough_amount(io, env, id),
        CREATE_WATER => pump::create_water(io, env, id),
        DO_SPLASH => sprinkler::do_splash(io, env, id),
        crate::laser::VISIBILITY_CHECK => crate::laser::visibility_check(io, env, id),
        crate::fog::CHECK_TRIGGER => crate::fog::check_trigger(io, env, id),
        _ => return false,
    }
    true
}

/// The ServerInit (SlidingProgressDoor: Spawn) work of the classes that need nothing from the host.
pub fn server_init(io: &mut Io, id: u64) {
    match &io.n(id).kind {
        Kind::Solar(_) => crate::solar::server_init(io, id),
        Kind::Wheel(_) => crate::wheel::server_init(io, id),
        Kind::ProgressDoor(d) if d.sliding.is_some() => kinetic::sliding_spawn(io, id),
        _ => {}
    }
}

/// `ItemBasedFlowRestrictor.TickPassthroughItemDecay`: the item's condition is the host's.
pub const DECAY: &str = "TickPassthroughItemDecay";

/// `ItemBasedFlowRestrictor.ServerInit`'s `InvokeRandomized(TickPassthroughItemDecay, 1, 1, 0.015)`.
pub fn restrictor_server_init(io: &mut Io, id: u64) {
    io.invoke_randomized(id, DECAY, 1.0, 1.0, 0.015);
    gearbox::server_init(io, id);
}
