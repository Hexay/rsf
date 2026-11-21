//! Per-class fields ↔ `Kind` (the probe's `@IOEntity` names; floats as bits).

use serde_json::{Map, Value};

use super::fields::{b, f, i, list, put};
use crate::kind::Kind;
use rsf_vectors::format::f32_val;

/// Overwrites `kind`'s class defaults with what `v` holds.
pub fn read(kind: &mut Kind, ty: &str, v: &Map<String, Value>) -> Result<(), String> {
    let need_i = |k: &str| i(v, k).ok_or(format!("{ty}.{k} missing"));
    match kind {
        Kind::Generator(g) => {
            g.electric_amount = f(v, "electricAmount").unwrap_or(g.electric_amount);
            g.required_powergrid_stage = i(v, "requiredPowergridStage").unwrap_or(0);
            g.if_powergrid_disabled = i(v, "ifPowergridDisabled").unwrap_or(0);
            g.current_powergrid_stage = i(v, "currentPowergridStage").unwrap_or(0);
        }
        Kind::Battery(bt) => {
            bt.max_output = need_i("maxOutput")?;
            bt.max_capactiy_seconds = f(v, "maxCapactiySeconds").ok_or("maxCapactiySeconds")?;
            bt.rust_watt_seconds = f(v, "rustWattSeconds").ok_or("rustWattSeconds")?;
            bt.maximum_inbound_energy_ratio = f(v, "maximumInboundEnergyRatio").unwrap_or(4.0);
            bt.rechargable = b(v, "rechargable").unwrap_or(false);
            bt.charge_ratio = f(v, "chargeRatio").unwrap_or(0.25);
            bt.active_drain = i(v, "activeDrain").unwrap_or(0);
            bt.last_charge_in = f(v, "lastChargeIn").unwrap_or(0.0);
            bt.was_loaded = b(v, "wasLoaded").unwrap_or(false);
            bt.last_discharge_check = f(v, "lastDischargeCheck").unwrap_or(0.0);
            bt.input_history = list(v, "inputHistory").iter().filter_map(Value::as_i64).map(|x| x as i32).collect();
        }
        Kind::Branch { branch_amount } => *branch_amount = need_i("branchAmount")?,
        Kind::Light { consumption } if ty != "OrientableLight" => *consumption = need_i("powerConsumption")?,
        Kind::Plain { consumption } if matches!(ty, "Fridge" | "RespawnableLootFridge" | "VendingMachine" | "NPCVendingMachine") => *consumption = need_i("PowerConsumption")?,
        Kind::CustomDoor(c) => {
            c.target_door = v.get("targetDoor").and_then(Value::as_u64);
            c.input_open_amount = i(v, "inputOpenAmount").unwrap_or(0);
            c.input_close_amount = i(v, "inputCloseAmount").unwrap_or(0);
            c.delayed_action = i(v, "delayedAction").unwrap_or(0);
        }
        Kind::And(p) | Kind::Or(p) | Kind::Blocker(p) => {
            p.input1_amount = i(v, "input1Amount").unwrap_or(0);
            p.input2_amount = i(v, "input2Amount").unwrap_or(0);
        }
        Kind::Xor(x) => {
            x.input1_amount = i(v, "input1Amount").unwrap_or(0);
            x.input2_amount = i(v, "input2Amount").unwrap_or(0);
            x.input1_set = b(v, "input1Set").unwrap_or(false);
            x.input2_set = b(v, "input2Set").unwrap_or(false);
            x.first_run = b(v, "firstRun").unwrap_or(true);
        }
        Kind::Combiner(c) => {
            for (n, k) in ["input1Amount", "input2Amount", "input3Amount"].iter().enumerate() {
                c[n] = i(v, k).unwrap_or(0);
            }
        }
        Kind::Timer(t) => {
            t.timer_length = f(v, "timerLength").unwrap_or(t.timer_length);
            t.time_passed = f(v, "timePassed").unwrap_or(0.0);
            t.input1_amount = f(v, "input1Amount").unwrap_or(0.0);
            t.server_start_time = f(v, "serverStartTime").unwrap_or(-1.0);
        }
        Kind::DoorManipulator(d) => {
            d.target_door = v.get("targetDoor").and_then(Value::as_u64);
            d.entity_ref = v.get("entityRef.uid").and_then(Value::as_u64).unwrap_or(0);
            d.power_action = i(v, "powerAction").unwrap_or(0);
            d.toggle = b(v, "toggle").unwrap_or(true);
        }
        Kind::PressButton(p) => {
            p.press_duration = f(v, "pressDuration").unwrap_or(p.press_duration);
            p.press_power_time = f(v, "pressPowerTime").unwrap_or(p.press_power_time);
            p.press_power_amount = i(v, "pressPowerAmount").unwrap_or(p.press_power_amount);
            p.small_burst = b(v, "smallBurst").unwrap_or(p.small_burst);
        }
        Kind::DummySwitch { duration } => *duration = f(v, "duration").unwrap_or(*duration),
        Kind::FlowRestrictor { has_item, gear } => {
            if let Some(g) = gear {
                super::kinetic::gear_read(g, v);
            }
            // HasPassthroughItem: a valid item in slot 0 (PassthroughItemId) not worn out
            let id = i(v, "__sync_PassthroughItemId").unwrap_or(0);
            let loss = f(v, "passthroughItemConditionLossPerSec").unwrap_or(0.0);
            let worn = list(v, "inventory.itemList.*.condition").first().and_then(rsf_vectors::format::f32_of).is_some_and(|c| c <= 0.0);
            *has_item = id != 0 && !(loss > 0.0 && worn);
        }
        Kind::PowergridAccess { current_powergrid_stage } => *current_powergrid_stage = i(v, "currentPowergridStage").unwrap_or(0),
        Kind::RfBroadcaster { frequency } | Kind::RfReceiver { frequency } => *frequency = i(v, "frequency").unwrap_or(0),
        Kind::Microphone { power_cost, is_static } => {
            *power_cost = i(v, "PowerCost").unwrap_or(*power_cost);
            *is_static = b(v, "IsStatic").unwrap_or(false);
        }
        Kind::AutoTurret(t) => {
            t.booting = b(v, "booting").unwrap_or(false);
            t.total_ammo = i(v, "totalAmmo").unwrap_or(0);
            t.has_target = v.get("target").is_some_and(|x| !x.is_null());
            t.power_order = i(v, "PowerOrder").unwrap_or(0);
            let ids = |k: &str| list(v, k).iter().filter_map(Value::as_u64).collect();
            t.nearby = ids("nearbyTurrets");
            t.interfering = ids("interferringTurrets");
            t.is_lootable = b(v, "isLootable").unwrap_or(true);
            t.auth_dirty = b(v, "authDirty").unwrap_or(false);
            // the field initializer (truth's prefab fields lack it): a first target is aimed at at once
            t.target_visible = b(v, "targetVisible").unwrap_or(true);
        }
        k @ (Kind::Solar(_) | Kind::Wheel(_) | Kind::FlipFlop(_) | Kind::Counter(_) | Kind::Rand(_) | Kind::Windmill(_) | Kind::Hbhf(_) | Kind::CeilingLight { .. }) => {
            super::queued::read(k, v);
        }
        k @ (Kind::ProgressDoor(_) | Kind::WheelSwitch(_) | Kind::Tank(_)) => super::kinetic::read(k, v),
        k @ (Kind::Liquid(_) | Kind::Sprinkler(_)) => super::fluid::read(k, v),
        Kind::Biofuel(x) => super::biofuel::read(x, v)?,
        Kind::Igniter(x) => {
            x.consumption = i(v, "PowerConsumption").unwrap_or(x.consumption);
            x.start_delay = f(v, "IgniteStartDelay").unwrap_or(x.start_delay);
            x.frequency = f(v, "IgniteFrequency").unwrap_or(x.frequency);
        }
        Kind::PressurePad(x) => {
            x.press_power_time = f(v, "pressPowerTime").unwrap_or(x.press_power_time);
            x.press_power_amount = i(v, "pressPowerAmount").unwrap_or(x.press_power_amount);
        }
        Kind::Tesla(x) => {
            x.power_to_damage_ratio = f(v, "powerToDamageRatio").unwrap_or(x.power_to_damage_ratio);
            x.discharge_tick_rate = f(v, "dischargeTickRate").unwrap_or(x.discharge_tick_rate);
            x.max_discharge_self_damage_seconds = f(v, "maxDischargeSelfDamageSeconds").unwrap_or(x.max_discharge_self_damage_seconds);
            x.max_damage_output = f(v, "maxDamageOutput").unwrap_or(x.max_damage_output);
            x.power_for_heavy_shorting = i(v, "powerForHeavyShorting").unwrap_or(x.power_for_heavy_shorting);
            x.last_discharge_time = f(v, "lastDischargeTime").unwrap_or(x.last_discharge_time);
        }
        Kind::Strobe(x) => {
            x.burn_rate = f(v, "burnRate").unwrap_or(x.burn_rate);
            x.life_time_seconds = f(v, "lifeTimeSeconds").unwrap_or(x.life_time_seconds);
        }
        Kind::Spooky(x) => {
            x.sound_spacing = f(v, "soundSpacing").unwrap_or(x.sound_spacing);
            x.sound_spacing_rand = f(v, "soundSpacingRand").unwrap_or(x.sound_spacing_rand);
        }
        Kind::Elevator(x) => {
            for (k, a) in list(v, "previousPowerAmount").iter().filter_map(Value::as_i64).take(3).enumerate() {
                x.previous_power_amount[k] = a as i32;
            }
        }
        Kind::Plain { .. } | Kind::Light { .. } | Kind::Switch | Kind::Splitter | Kind::CardReader | Kind::Cctv | Kind::Laser | Kind::StorageMonitor | Kind::Crafter | Kind::StorageAdaptor { .. } | Kind::Conveyor(_) | Kind::Hopper | Kind::FluidSwitch(_) | Kind::Unported(_) => {}
        Kind::Clock { is_ringing } => *is_ringing = b(v, "isRinging").unwrap_or(false),
        Kind::OilSwitch { multiplier } => *multiplier = f(v, "OilOutputMultiplier").unwrap_or(1.0),
        Kind::Device(d) => super::device::read(d, v),
        Kind::Fog(x) => {
            x.fog_length = f(v, "fogLength").unwrap_or(x.fog_length);
            x.nozzle_blast_duration = f(v, "nozzleBlastDuration").unwrap_or(x.nozzle_blast_duration);
            x.fuel_per_sec = f(v, "fuelPerSec").unwrap_or(x.fuel_per_sec);
            x.pending_fuel = f(v, "pendingFuel").unwrap_or(x.pending_fuel);
        }
        Kind::Neon(x) => {
            x.power_consumption = i(v, "powerConsumption").unwrap_or(x.power_consumption);
            x.animation_speed = f(v, "animationSpeed").unwrap_or(x.animation_speed);
            x.current_frame = i(v, "currentFrame").unwrap_or(x.current_frame);
            x.is_animating = b(v, "isAnimating").unwrap_or(false);
        }
    }
    Ok(())
}

/// A HashSet-valued field with its members sorted (vanilla's order is its buckets').
pub fn normalize(field: &str, v: &Value) -> Value {
    match (field, v) {
        ("nearbyTurrets" | "interferringTurrets", Value::Array(a)) => {
            let mut s: Vec<u64> = a.iter().filter_map(Value::as_u64).collect();
            s.sort_unstable();
            Value::Array(s.into_iter().map(Value::from).collect())
        }
        // a null slot array (MicrophoneStand's IO child) is no slots
        (f, Value::Null) if f.starts_with("inputs.*.") || f.starts_with("outputs.*.") => Value::Array(Vec::new()),
        _ => v.clone(),
    }
}

/// The modelled class fields, as the probe writes them.
pub fn write(kind: &Kind, m: &mut Map<String, Value>) {
    match kind {
        Kind::Generator(g) => put(m, "currentPowergridStage", g.current_powergrid_stage),
        Kind::Battery(bt) => {
            put(m, "rustWattSeconds", f32_val(bt.rust_watt_seconds));
            put(m, "activeDrain", bt.active_drain);
            put(m, "lastChargeIn", f32_val(bt.last_charge_in));
            put(m, "wasLoaded", bt.was_loaded);
            put(m, "lastDischargeCheck", f32_val(bt.last_discharge_check));
            put(m, "inputHistory", Value::Array(bt.input_history.iter().map(|&x| Value::from(x)).collect()));
        }
        Kind::Branch { branch_amount } => put(m, "branchAmount", *branch_amount),
        Kind::And(p) | Kind::Or(p) | Kind::Blocker(p) => {
            put(m, "input1Amount", p.input1_amount);
            put(m, "input2Amount", p.input2_amount);
        }
        Kind::Xor(x) => {
            put(m, "input1Amount", x.input1_amount);
            put(m, "input2Amount", x.input2_amount);
            put(m, "input1Set", x.input1_set);
            put(m, "input2Set", x.input2_set);
            put(m, "firstRun", x.first_run);
        }
        Kind::Combiner(c) => {
            put(m, "input1Amount", c[0]);
            put(m, "input2Amount", c[1]);
            put(m, "input3Amount", c[2]);
        }
        Kind::Timer(t) => {
            put(m, "timerLength", f32_val(t.timer_length));
            put(m, "timePassed", f32_val(t.time_passed));
            put(m, "input1Amount", f32_val(t.input1_amount));
            put(m, "serverStartTime", f32_val(t.server_start_time));
        }
        Kind::DoorManipulator(d) => {
            put(m, "targetDoor", d.target_door.map(Value::from).unwrap_or(Value::Null));
            put(m, "entityRef.uid", d.entity_ref);
            put(m, "toggle", d.toggle);
        }
        Kind::CustomDoor(c) => {
            put(m, "targetDoor", c.target_door.map(Value::from).unwrap_or(Value::Null));
            put(m, "inputOpenAmount", c.input_open_amount);
            put(m, "inputCloseAmount", c.input_close_amount);
            put(m, "delayedAction", c.delayed_action);
        }
        Kind::PowergridAccess { current_powergrid_stage } => put(m, "currentPowergridStage", *current_powergrid_stage),
        Kind::RfBroadcaster { frequency } | Kind::RfReceiver { frequency } => put(m, "frequency", *frequency),
        Kind::AutoTurret(t) => {
            put(m, "booting", t.booting);
            put(m, "PowerOrder", t.power_order);
            let ids = |v: &[u64]| Value::Array(v.iter().map(|&x| Value::from(x)).collect());
            put(m, "nearbyTurrets", normalize("nearbyTurrets", &ids(&t.nearby)));
            put(m, "interferringTurrets", normalize("interferringTurrets", &ids(&t.interfering)));
            put(m, "isLootable", t.is_lootable);
            put(m, "authDirty", t.auth_dirty);
            put(m, "targetVisible", t.target_visible);
        }
        k @ (Kind::Solar(_) | Kind::Wheel(_) | Kind::FlipFlop(_) | Kind::Counter(_) | Kind::Rand(_) | Kind::Windmill(_) | Kind::Hbhf(_) | Kind::CeilingLight { .. }) => {
            super::queued::write(k, m);
        }
        k @ (Kind::ProgressDoor(_) | Kind::WheelSwitch(_) | Kind::Tank(_)) => super::kinetic::write(k, m),
        k @ (Kind::Liquid(_) | Kind::Sprinkler(_)) => super::fluid::write(k, m),
        Kind::Biofuel(x) => super::biofuel::write(x, m),
        Kind::FlowRestrictor { gear: Some(g), .. } => super::kinetic::gear_write(g, m),
        Kind::Elevator(x) => put(m, "previousPowerAmount", Value::Array(x.previous_power_amount.iter().map(|&a| Value::from(a)).collect())),
        Kind::Device(d) => super::device::write(d, m),
        Kind::Plain { .. }
        | Kind::Igniter(_)
        | Kind::Spooky(_)
        | Kind::PressurePad(_)
        | Kind::Strobe(_)
        | Kind::Laser
        | Kind::StorageMonitor
        | Kind::Crafter
        | Kind::StorageAdaptor { .. }
        | Kind::Conveyor(_)
        | Kind::Hopper
        | Kind::Fog(_)
        | Kind::Neon(_)
        | Kind::FluidSwitch(_)
        | Kind::Tesla(_)
        | Kind::Clock { .. }
        | Kind::Light { .. }
        | Kind::Switch
        | Kind::Splitter
        | Kind::CardReader
        | Kind::PressButton(_)
        | Kind::DummySwitch { .. }
        | Kind::FlowRestrictor { .. }
        | Kind::OilSwitch { .. }
        | Kind::Microphone { .. }
        | Kind::Cctv
        | Kind::Unported(_) => {}
    }
}
