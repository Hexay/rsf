//! `rsf.dumpveh` as tools/tap ScenarioInput.cs logs it: per live tagged `BaseVehicle` (tag order)
//! `veh <tag> <type> <flags> <fuel> <pendingFuel> <nextFuelCheckTime> <cachedHasFuel> <throttle>
//! <brake> <health> <driver> <speed> <steer> <engines>` (a helicopter's `h=` input state, a pedal
//! bike's `k=SprintPercentRemaining:HumanFuelSystem.GetFuelFraction`), floats as bits.

use bevy_ecs::prelude::*;

use super::Engine;
use super::car::{ModuleEngine, children};
use super::scenario::{DepthPins, Dumps, FlagPins, SpeedPins};
use super::storage::Loadout;
use crate::entity::Networkable;
use crate::loot::LootInventory;

fn b(f: f32) -> String {
    format!("0x{:08x}", f.to_bits())
}

fn cs(v: bool) -> &'static str {
    if v { "True" } else { "False" }
}

/// Tags dumped as vehicles: only those dump as `gone` once destroyed.
#[derive(Resource, Default)]
struct Vehicles(std::collections::HashSet<String>);

/// Logs one dump (and keeps it in [`Dumps`] when present); the number of vehicles dumped.
pub fn dump(world: &mut World) -> usize {
    let Some(s) = world.get_resource::<crate::scenario::Scenario>() else { return 0 };
    let (tags, _) = s.tags();
    let mut tags: Vec<(String, Entity)> = tags.iter().map(|(k, &e)| (k.clone(), e)).collect();
    tags.sort();
    let mut lines = Vec::new();
    for (tag, e) in tags {
        if world.get_entity(e).is_err() {
            // the tap's `is BaseVehicle` test still sees a destroyed vehicle's type, a player's not
            if world.get_resource::<Vehicles>().is_some_and(|v| v.0.contains(&tag)) {
                lines.push(format!("{tag} gone"));
            }
            continue;
        }
        if let Some(m) = crate::vehicle::mlrs::dump_fields(world, e) {
            let (f, h) = (crate::base::flags::get(world, e), crate::combat::state::health(world, e));
            lines.push(format!("{tag} MLRS {f} {} m={m}", b(h)));
            continue;
        }
        let Some(ty) = crate::vehicle::prefab(world, e).filter(|i| i.is("BaseVehicle") || i.is("DiverPropulsionVehicle")).map(|i| i.type_name.clone()) else { continue };
        world.get_resource_or_init::<Vehicles>().0.insert(tag.clone());
        lines.push(format!("{tag} {ty} {}", fields(world, e, &tag)));
    }
    for l in &lines {
        tracing::info!("[rsf-tap] veh {l}");
    }
    let n = lines.iter().filter(|l| !l.ends_with(" gone")).count();
    if let Some(mut d) = world.get_resource_mut::<Dumps>() {
        d.0.push(lines);
    }
    n
}

fn fields(world: &mut World, e: Entity, tag: &str) -> String {
    let flags = crate::base::flags::get(world, e);
    let tank = crate::vehicle::loot::fuel_storage(world, e);
    let amount = tank.and_then(|t| world.get::<LootInventory>(t)).map_or(-1, |c| c.0.items.iter().map(|i| i.amount).sum::<i32>());
    let model = world.get::<Engine>(e).map(|en| en.0.clone());
    let fs = model.as_ref().map(|v| v.fuel).unwrap_or_default();
    let human = fs.human.map(|h| {
        let env = &mut super::env::WorldEnv::new(world, e);
        (rsf_vehicle::human::get_fuel_amount(env, h), rsf_vehicle::human::get_fuel_fraction(env, h))
    });
    let amount = human.map_or(amount, |h| h.0);
    let [throttle, brake, steer] = super::driving_inputs(world, e).map_or([0.0; 3], |i| i.0);
    let health = crate::combat::state::health(world, e);
    let driver = crate::vehicle::driver(world, e).and_then(|p| world.get::<Networkable>(p)).map_or(0, |n| n.id.0);
    // the tap's `GetSpeed` column is a GroundVehicle's: 0 for a horse
    let horse = model.as_ref().is_some_and(|v| v.kind == rsf_vehicle::Kind::Horse);
    let speed = if horse { 0.0 } else { pinned(world, tag).unwrap_or_else(|| crate::vehicle::hurt_tick::speed(world, e)) };
    let ram = crate::vehicle::prefab(world, e).is_some_and(|p| p.is("BatteringRam"));
    let engines = match model.as_ref().map(|v| (v.kind, v.heli)) {
        _ if ram => crate::vehicle::ram_attack::dump(world, e),
        Some((rsf_vehicle::Kind::ModularCar, _)) => engines(world, e),
        Some((rsf_vehicle::Kind::Heli, h)) => {
            let gc = cs(h.ground_control);
            let heli = format!("h={}:{}:{}:{}:{gc}:{}:{}", b(h.throttle), b(h.roll), b(h.yaw), b(h.pitch), b(h.last_player_input_time), b(h.last_engine_on_time));
            match super::rockets::pod_of(world, e) {
                Some((pod, def)) => {
                    let since = world.get::<super::rockets::Pod>(pod).map_or(0, |p| p.since_reload);
                    let (n, flare) = (super::rockets::rocket_amount(world, pod, &def), super::rockets::has_flare_ammo(world, pod, &def));
                    format!("{heli} a={n}:{since}:{}{}", cs(flare), super::turret::dump(world, e))
                }
                None => heli,
            }
        }
        Some((rsf_vehicle::Kind::Rowboat | rsf_vehicle::Kind::Rhib, _)) => {
            let bt = model.as_ref().map(|v| v.boat).unwrap_or_default();
            format!("b={}:{}:{}:{}", b(bt.steering), b(bt.gas_pedal), b(bt.last_had_driver), b(bt.target_gas))
        }
        Some((rsf_vehicle::Kind::Horse, _)) => super::horse::dump(&model.as_ref().map(|v| v.horse).unwrap_or_default()),
        Some((rsf_vehicle::Kind::Kayak, _)) => kayak(world, model.as_ref().map(|v| v.kayak).unwrap_or_default()),
        Some((rsf_vehicle::Kind::Submarine, _)) => sub(world, model.as_ref().map(|v| v.sub).unwrap_or_default()),
        Some((rsf_vehicle::Kind::Dpv, _)) => {
            let mut v = model.clone().unwrap_or_default();
            v.flags = flags;
            let now = crate::determinism::start::time(world);
            format!("d={}:{}", b(rsf_vehicle::sub::up_down_input(&v, now)), b(now - v.sub.last_used))
        }
        Some((rsf_vehicle::Kind::Train, _)) => {
            let t = model.as_ref().map(|v| v.train.clone()).unwrap_or_default();
            let [fuel, cars, lined] = t.syncs;
            format!("t={}:{}:{}:{}:{fuel}:{cars}:{lined}", t.throttle, b(t.button_hold), b(t.ct.track_speed), t.track_selection)
        }
        _ => match (human, model.as_ref()) {
            (Some((_, fraction)), Some(v)) => format!("k={}:{}", b(v.ride.sprint_left), b(fraction)),
            _ => "-".into(),
        },
    };
    let engines = match crate::vehicle::boat_load::saved_ids(world, e) {
        Some(ids) => format!("{engines} {}", motor_boat(world, e, ids)),
        None => engines,
    };
    format!(
        "{flags} {amount} {} {} {} {} {} {} {driver} {} {} {engines}",
        b(fs.pending_fuel),
        b(fs.next_fuel_check_time),
        cs(fs.cached_has_fuel),
        b(throttle),
        b(brake),
        b(health),
        b(speed),
        b(steer)
    )
}

/// `mb=storageid:fuelStorageID` (tools/tap ScenarioInput.MotorBoat), each as an offset from the
/// boat's net id (ids differ between the runs), `-` unset.
fn motor_boat(world: &World, e: Entity, (unit, fuel): (u64, u64)) -> String {
    let own = world.get::<Networkable>(e).map_or(0, |n| n.id.0) as i64;
    let off = |id: u64| if id == 0 { "-".to_owned() } else { (id as i64 - own).to_string() };
    format!("mb={}:{}", off(unit), off(fuel))
}

/// `e=` per engine module `IsUsable:accel:top:economy:overall/<storage>/<parts>`.
fn engines(world: &mut World, car: Entity) -> String {
    let mut out = Vec::new();
    for m in children(world, car, "VehicleModuleEngine") {
        let Some(me) = world.get::<ModuleEngine>(m).map(|x| x.0) else { continue };
        let storage = children(world, m, "EngineStorage").first().copied();
        let st = storage.and_then(|s| world.get::<Loadout>(s)).map_or("-".into(), |l| {
            let l = l.0;
            format!("{}:{}:{}:{}", cs(l.is_usable), b(l.acceleration_boost), b(l.top_speed_boost), b(l.fuel_economy_boost))
        });
        let parts = storage.and_then(|s| world.get::<LootInventory>(s)).map_or("-".into(), |c| {
            let mut items: Vec<_> = c.0.items.iter().collect();
            items.sort_by_key(|i| i.position);
            items.iter().map(|i| format!("{}@{}@{}", i.position, i.itemid, b(i.condition.map_or(0.0, |c| c.0)))).collect::<Vec<_>>().join(",")
        });
        out.push(format!(
            "{}:{}:{}:{}:{}/{st}/{parts}",
            cs(me.is_usable),
            b(me.perf_acceleration),
            b(me.perf_top_speed),
            b(me.perf_fuel_economy),
            b(me.perf_overall)
        ));
    }
    format!("e={}", out.join(";"))
}

/// `s=throttle:upDown:rudder:oxygen:curSubDepthY:timeSinceLastUsed` (`_upDown`, the field).
fn sub(world: &World, s: rsf_vehicle::sub::Sub) -> String {
    let since = crate::determinism::start::time(world) - s.last_used;
    format!("s={}:{}:{}:{}:{}:{}", b(s.throttle), b(s.up_down), b(s.rudder), b(s.oxygen), b(s.depth), b(since))
}

/// `y=paddle cooldown 0:1:timeSinceLastUsed:<fixedDragUpdate cooldown:cachedValue | ->` (TimeSince
/// values).
fn kayak(world: &World, k: rsf_vehicle::kayak::Kayak) -> String {
    let now = crate::determinism::start::time(world);
    let drag = k.drag.map_or("-".into(), |(zero, d)| format!("{}:{}", b(now - zero), b(d)));
    format!("y={}:{}:{}:{drag}", b(now - k.paddled[0]), b(now - k.paddled[1]), b(now - k.last_used))
}

fn pinned(world: &World, tag: &str) -> Option<f32> {
    let frame = world.get_resource::<crate::scenario::Scenario>()?.tags().1;
    world.get_resource::<SpeedPins>()?.0.get(&(tag.to_owned(), frame)).copied()
}

fn tag_of(world: &World, e: Entity) -> Option<String> {
    let (tags, _) = world.get_resource::<crate::scenario::Scenario>()?.tags();
    Some(tags.iter().find(|(_, x)| **x == e)?.0.clone())
}

/// The world check's pinned `GetSpeed` of `e` this frame (by its tag).
pub fn pinned_speed(world: &World, e: Entity) -> Option<f32> {
    world.get_resource::<SpeedPins>()?;
    pinned(world, &tag_of(world, e)?)
}

/// The world check's pinned flags of `e` for a fixed step: the next dump's (the step runs before
/// the scenario's frame counter moves on).
pub fn pinned_flags(world: &World, e: Entity) -> Option<i32> {
    let frame = world.get_resource::<crate::scenario::Scenario>()?.tags().1 + 1;
    world.get_resource::<FlagPins>()?.0.get(&(tag_of(world, e)?, frame)).copied()
}

/// The world check's pinned `curSubDepthY` (a train's track speed) of `e` for a fixed step (as
/// [`pinned_flags`]).
pub fn pinned_depth(world: &World, e: Entity) -> Option<f32> {
    let frame = world.get_resource::<crate::scenario::Scenario>()?.tags().1 + 1;
    world.get_resource::<DepthPins>()?.0.get(&(tag_of(world, e)?, frame)).copied()
}
