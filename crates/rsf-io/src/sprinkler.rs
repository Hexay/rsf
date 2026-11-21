//! Sprinkler: a fluid consumer that splashes what its container drains into it on the
//! splashables around its eyes (planters through the host's farming splash path).

use crate::env::{Env, Splashable};
use crate::graph::{Io, ON, RESERVED3, Send};
use crate::kind::Kind;
use crate::base;
use crate::trace::{int, traced};

#[derive(Debug, Clone, PartialEq)]
pub struct Sprinkler {
    pub splash_frequency: f32,
    pub water_per_splash: i32,
    pub decay_per_splash: f32,
    /// `currentFuelType` (shortname) and `currentFuelSource`.
    pub fuel_type: Option<String>,
    pub fuel_source: Option<u64>,
    /// `cachedSplashables` (a HashSet filled once per refresh: insertion order).
    pub cached: Vec<Splashable>,
    /// `TimeSince` fields' stored `Time.time`.
    pub update_splashable_cache: f32,
    pub time_since_fuel_type_request: f32,
    pub force_update_splashables: bool,
    /// `Eyes.position`, `transform.up` (world).
    pub eyes: [f32; 3],
    pub up: [f32; 3],
}

impl Default for Sprinkler {
    fn default() -> Self {
        Self {
            splash_frequency: 1.0,
            water_per_splash: 1,
            decay_per_splash: 0.8,
            fuel_type: None,
            fuel_source: None,
            cached: Vec::new(),
            update_splashable_cache: 0.0,
            time_since_fuel_type_request: 0.0,
            force_update_splashables: false,
            eyes: [0.0; 3],
            up: [0.0, 1.0, 0.0],
        }
    }
}

pub const DO_SPLASH: &str = "DoSplash";
/// Host: `Hurt(DecayPerSplash)` after a splash.
pub const HURT: &str = "Sprinkler.Hurt";

pub fn s(io: &Io, id: u64) -> &Sprinkler {
    match &io.n(id).kind {
        Kind::Sprinkler(x) => x,
        k => panic!("{id} is not a Sprinkler: {k:?}"),
    }
}

fn sm(io: &mut Io, id: u64) -> &mut Sprinkler {
    match &mut io.m(id).kind {
        Kind::Sprinkler(x) => x,
        k => panic!("{id} is not a Sprinkler: {k:?}"),
    }
}

/// port: Sprinkler.DesiredPower — no main-slot or flicker test.
pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "Sprinkler.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| if io.n(id).current_energy < 2 { 0 } else { 2 })
}

/// port: Sprinkler.UpdateHasPower
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "Sprinkler.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_has_power(io, id, amount, slot);
        refresh_sprinkler_state(io, id, Some(amount));
    })
}

/// port: Sprinkler.CalculateCurrentEnergy
pub fn calculate_current_energy(io: &mut Io, id: u64, amount: i32, slot: i32) -> i32 {
    traced(io, "Sprinkler.CalculateCurrentEnergy", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |_| amount)
}

/// port: Sprinkler.RefreshSprinklerState(int)
/// port: Sprinkler.RefreshSprinklerState() — `None`: the public overload (`currentEnergy`).
pub fn refresh_sprinkler_state(io: &mut Io, id: u64, flow: Option<i32>) {
    let args = || flow.map(|f| vec![("availableFlow", int(f))]).unwrap_or_default();
    traced(io, "Sprinkler.RefreshSprinklerState", Some(id), args, |io| {
        let Some(flow) = flow else {
            let e = io.n(id).current_energy;
            return refresh_sprinkler_state(io, id, Some(e));
        };
        let on = flow >= 2;
        let radioactive = on && s(io, id).fuel_type.as_deref().is_some_and(radioactive);
        io.flags_scope(id, Some(Send::Update), |io| {
            io.m(id).set(ON, on);
            io.m(id).set(RESERVED3, radioactive);
        });
        if on {
            if !io.is_invoking(id, DO_SPLASH) {
                let f = s(io, id).splash_frequency;
                io.invoke_randomized(id, DO_SPLASH, f * 0.5, f, f * 0.2);
                sm(io, id).force_update_splashables = true;
            }
        } else {
            if io.is_invoking(id, DO_SPLASH) {
                io.cancel_invoke(id, DO_SPLASH);
            }
            sm(io, id).fuel_source = None;
        }
    })
}

/// `ItemDefinition.baseRadioactivity > 0` for a liquid.
pub fn radioactive(short: &str) -> bool {
    short == "water.radioactive"
}

/// port: Sprinkler.SetFuelType
pub fn set_fuel_type(io: &mut Io, id: u64, def: Option<&str>, source: Option<u64>) {
    let args = || vec![("source", source.map_or(serde_json::Value::Null, serde_json::Value::from))];
    traced(io, "Sprinkler.SetFuelType", Some(id), args, |io| {
        let x = sm(io, id);
        if x.fuel_type.as_deref() != def {
            x.force_update_splashables = true;
        }
        x.fuel_type = def.map(str::to_string);
        x.fuel_source = source;
        refresh_sprinkler_state(io, id, None);
    })
}

/// port: Sprinkler.DoSplash — `WaterPerSplash` shared between the cached splashables (re-found
/// every 4 splash periods by the host: grid, OBB, line of sight) that want it.
pub fn do_splash(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "Sprinkler.DoSplash", Some(id), Vec::new, |io| {
        let now = io.clock.time;
        let x = s(io, id).clone();
        let Some(fuel) = x.fuel_type.clone() else {
            if now - x.time_since_fuel_type_request > x.splash_frequency * 2.0 {
                sm(io, id).time_since_fuel_type_request = now;
                base::send_changed_to_root(io, id, true);
            }
            return;
        };
        let mut num = x.water_per_splash;
        if now - x.update_splashable_cache > x.splash_frequency * 4.0 || x.force_update_splashables {
            let mut found = Vec::new();
            for c in env.splash_candidates(id, x.eyes, x.up, !radioactive(&fuel)) {
                if crate::liquid_env::is_visible(io, env, c.id, x.eyes) && !found.contains(&c) {
                    found.push(c);
                }
            }
            let y = sm(io, id);
            (y.cached, y.force_update_splashables, y.update_splashable_cache) = (found, false, now);
        }
        let mut list = Vec::new();
        for c in s(io, id).cached.clone() {
            if crate::liquid_env::wants_splash(io, env, c, &fuel, num) {
                list.push(c);
            }
        }
        if !list.is_empty() {
            let n = list.len() as i32;
            let (num2, num3) = (num / n, (num % n) as f32 / n as f32);
            for c in list {
                let r = io.value(env, "Sprinkler.DoSplash", id);
                let amount = num2 + i32::from(r < num3);
                if crate::liquid_env::wants_splash(io, env, c, &fuel, amount) {
                    num -= crate::liquid_env::splash(io, env, c, &fuel, amount);
                    if num <= 0 {
                        break;
                    }
                }
            }
        }
        if x.decay_per_splash > 0.0 {
            io.host_invokes.push((id, HURT));
        }
    })
}
