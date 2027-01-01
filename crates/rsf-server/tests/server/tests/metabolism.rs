//! `PlayerMetabolism` against vanilla: corpus 2026-10-24-vanilla-build-realclient-1's
//! `UpdateMetabolism` values (player idle and naked in the cold, 149.172 s → 151.294 s → 185.297
//! s), the 2.125 s cadence, starving, eating and the recovery chance.

use super::damage_fixture::{Fight, player};
use super::metabolism_fixture::*;
use crate::combat::wounded::WOUNDED;
use crate::entity::player::Player;
use crate::metabolism::Metabolism;
use crate::metabolism::environment::ClimateTemperature;
use crate::net::NetCommand;
use crate::world::{HeightMap, WorldInfo};

/// Climate temperature that holds vanilla's core at −2.64 with heartrate 0.351.
const CLIMATE: f32 = -4.3972;

/// `n` Network periods with a still tick from both players every second.
fn run(f: &mut Fight, n: u32) -> Vec<NetCommand> {
    let mut out = Vec::new();
    for i in 0..n {
        if i % 16 == 0 {
            out.extend(f.wait(0.0));
        }
        out.extend(f.h.advance(PERIOD));
    }
    out
}

/// A's metabolism set to vanilla's at 149.172 s, the next player update running its tick.
fn cold_player() -> (Fight, bevy_ecs::entity::Entity) {
    let mut f = fight();
    f.h.sim.world_mut().insert_resource(ClimateTemperature(CLIMATE));
    let a = player(&f.h, 1);
    set_health(&mut f.h, a, 68.2224);
    edit(&mut f.h, a, |m| {
        m.calories.value = 140.1322;
        m.hydration.value = 93.1363;
        m.heartrate.value = 0.3513;
        m.temperature.value = -2.7017;
        m.since_tick = 1.0;    });
    (f, a)
}

fn close(got: f32, want: f32, what: &str) {
    assert!((got - want).abs() < 1e-3, "{what}: {got} vs vanilla {want}");
}

fn assert_vanilla(m: &Metabolism, health: f32, want: [f32; 5]) {
    close(health, want[0], "health");
    close(m.calories.value, want[1], "calories");
    close(m.hydration.value, want[2], "hydration");
    close(m.heartrate.value, want[3], "heartrate");
    close(m.temperature.value, want[4], "temperature");
}

#[test]
fn one_metabolism_tick_in_the_cold_matches_vanilla() {
    let (mut f, a) = cold_player();
    f.h.advance(PERIOD);
    let m = metabolism(&f.h, a);
    assert_eq!(m.since_tick, 0.0, "the tick ran");
    // corpus 151.294 s: cold damage 0.0076, idle heart → 0.05 then shivering → 0.3509.
    assert_vanilla(&m, health(&f.h, a), [68.2148, 140.0345, 93.1101, 0.3509, -2.6407]);
}

#[test]
fn sixteen_ticks_in_the_cold_match_vanilla_every_two_and_an_eighth_seconds() {
    let (mut f, a) = cold_player();
    f.h.advance(PERIOD);
    let mut sends = Vec::new();
    for _ in 0..16 * 34 {
        let at = f.h.now;
        let out = run(&mut f, 1);
        if rpc_ids(&out, 1).contains(&UPDATE_METABOLISM) {
            sends.push(at.as_secs_f64());
        }
    }
    // corpus 185.297 s.
    let m = metabolism(&f.h, a);
    assert_vanilla(&m, health(&f.h, a), [68.0933, 138.4745, 92.6912, 0.3509, -2.6421]);
    assert_eq!(sends.len(), 16, "{sends:?}");
    for w in sends.windows(2) {
        assert!((w[1] - w[0] - 2.125).abs() < 1e-6, "{sends:?}");
    }
}

#[test]
fn a_starving_player_takes_hunger_and_thirst_damage_and_goes_down() {
    let mut f = fight();
    let a = player(&f.h, 1);
    set_health(&mut f.h, a, 0.4);
    edit(&mut f.h, a, |m| {
        m.calories.value = 0.0;
        m.hydration.value = 0.0;
        m.since_tick = 1.0;    });
    f.h.advance(PERIOD);
    // 1.0625 × (1/12 + 2/15) = 0.2302 a tick, unprotected.
    let h = health(&f.h, a);
    assert!((h - (0.4 - 0.230_208)).abs() < 1e-4, "{h}");
    run(&mut f, 34);
    let p = f.h.sim.world().get::<Player>(a).unwrap();
    assert!(p.has(WOUNDED), "Hunger/Thirst are wounding damage: crawling, not dead");
}

#[test]
fn a_fed_player_heals_while_its_calories_pay() {
    let mut f = fight();
    let a = player(&f.h, 1);
    edit(&mut f.h, a, |m| {
        m.since_tick = 1.0;    });
    let (h0, m0) = (health(&f.h, a), metabolism(&f.h, a));
    assert!(m0.calories.value > 100.0 && h0 < 60.0, "{h0} {:?}", m0.calories);
    f.h.advance(PERIOD);
    let m = metabolism(&f.h, a);
    // RunMetabolism's regen: (0.6667 × (1 + kcal fraction / 2) / 5) hp a second, idle burn.
    let cost = 5.0 * 100.0 * 0.8 / 600.0 * (1.0 + m0.calories.value / 500.0 * 0.5);
    close(health(&f.h, a) - h0, cost / 5.0 * 1.0625, "healed");
    let heart = (m0.heartrate.value - 0.106_25).max(0.05);
    let burn = heart * 0.375 * 1.0625;
    close(m0.calories.value - m.calories.value, cost * 1.0625 + burn, "calories");
}

/// itemact-consume-s5: 60.24 hp under a tea of +10 % goes on healing, 0.6 of 110.
#[test]
fn a_tea_that_raises_the_max_health_raises_what_a_player_heals_to() {
    let mut f = fight();
    let a = player(&f.h, 1);
    set_health(&mut f.h, a, 62.0);
    let healed = |f: &mut Fight| {
        edit(&mut f.h, a, |m| m.since_tick = 1.0);
        let (h0, m0) = (health(&f.h, a), metabolism(&f.h, a));
        f.h.advance(PERIOD);
        (health(&f.h, a) - h0, m0.calories.value)
    };
    assert_eq!(healed(&mut f).0, 0.0);
    let tea = crate::modifiers::Modifier { source: 0, kind: 4, value: 0.1, duration: 600.0, time_remaining: 600.0 };
    crate::modifiers::get_mut(f.h.sim.world_mut(), a).add(tea, false);
    let (got, calories) = healed(&mut f);
    close(got, 110.0 * 0.8 / 600.0 * (1.0 + calories / 500.0 * 0.5) * 1.0625, "healed");
    crate::combat::state::set_any_health(f.h.sim.world_mut(), a, 200.0);
    close(health(&f.h, a), 110.0, "full");
}

#[test]
fn a_god_admin_takes_no_poison_damage_and_burns_no_calories() {
    let mut f = fight();
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    w.get_mut::<Player>(a).unwrap().flags |= crate::entity::player::flags::IS_ADMIN;
    // The 2026-10-27 session's ClientReady info.
    let conn = crate::net::ConnId(1);
    crate::conn::connection_mut(w, conn).unwrap().info.insert("global.god".into(), "True".into());
    edit(&mut f.h, a, |m| {
        m.poison.value = 20.0;
        m.since_tick = 1.0;    });
    let (h0, m0) = (health(&f.h, a), metabolism(&f.h, a));
    let out = f.h.advance(PERIOD);
    let m = metabolism(&f.h, a);
    assert!(health(&f.h, a) >= h0, "no poison hurt");
    assert!(m.calories.value >= m0.calories.value - cost_of_regen(&m0), "no calorie burn");
    assert!(m.poison.value < 20.0, "poison still wears off");
    let just_attacked = f.h.sim.world().resource::<crate::truth::StringPool>().get("Client_SetJustAttacked");
    assert!(!rpc_ids(&out, 1).contains(&just_attacked), "Hurt never ran");
}

/// RunMetabolism's regen cost a tick (it runs for a god too).
fn cost_of_regen(m0: &Metabolism) -> f32 {
    5.0 * 100.0 * 0.8 / 600.0 * (1.0 + m0.calories.value / 500.0 * 0.5) * 1.0625
}

#[test]
fn eating_applies_the_consumable_and_sends_a_full_update() {
    let mut f = fight();
    let a = player(&f.h, 1);
    let (uid, _) = give(&mut f.h, 1, MEDKIT, 1);
    set_health(&mut f.h, a, 30.0);
    let mut args = uid.to_le_bytes().to_vec();
    args.extend(7u32.to_le_bytes());
    args.extend(b"consume");
    f.h.send(1, rpc(super::harness::A_ID, crate::entity::rpc_inventory::ITEM_CMD, args));
    let m = metabolism(&f.h, a);
    assert_eq!(health(&f.h, a), 40.0, "Health 10 straight on");
    assert_eq!(m.pending_health.value, 100.0, "HealthOverTime 100");
    assert!(m.dirty, "ApplyChange: a full Save on the next update");
}

/// OfflineMetabolism: a disconnected sleeper's 1 s invoke runs a tick on every second call, and
/// its RunMetabolism only moves oxygen (no calorie burn).
#[test]
fn a_disconnected_sleeper_ticks_every_two_seconds_and_only_breathes() {
    let mut f = fight();
    let a = player(&f.h, 1);
    if let Some(mut p) = f.h.sim.world_mut().get_mut::<Player>(a) {
        p.owner = None;
        p.set(crate::entity::player::flags::SLEEPING, true);
    }
    edit(&mut f.h, a, |m| m.oxygen.value = 0.1);
    let calories = metabolism(&f.h, a).calories.value;
    let mut ticks = Vec::new();
    for i in 1..=16 * 7 {
        f.h.advance(PERIOD);
        if metabolism(&f.h, a).oxygen.value != 0.1 {
            ticks.push(i);
            edit(&mut f.h, a, |m| m.oxygen.value = 0.1);
        }
    }
    assert_eq!(ticks.len(), 3, "a tick every 2 s after the first invoke: {ticks:?}");
    // two runs of 1 s, each ±0.1 s, in 1/16 s frames
    assert!(ticks.windows(2).all(|w| (28..=36).contains(&(w[1] - w[0]))), "{ticks:?}");
    assert_eq!(metabolism(&f.h, a).calories.value, calories, "no burn while disconnected");
}

/// accept-silent-v1: `InvokeRandomized`'s draw moves each next run; a replay takes the recorded one of this sleeper.
#[test]
fn a_sleepers_next_tick_takes_its_recorded_jitter() {
    const SITE: &str = "DoTick/BasePlayer.OfflineMetabolism";
    let (call, _) = super::fishing::recorded_call(1);
    let jitter = crate::rand::UnityRandom::from_state([call[0], call[1], call[2], call[3]]).range(-0.1, 0.1);
    assert!(jitter.abs() > 0.01, "a draw that moves nothing proves nothing");
    let mut f = fight();
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let id = w.get::<crate::entity::Networkable>(a).unwrap().id.0;
    w.insert_resource(crate::rand::Draws::tagged([(SITE.to_owned(), vec![call])].into(), &[(SITE.to_owned(), vec![id])].into()));
    if let Some(mut p) = w.get_mut::<Player>(a) {
        p.owner = None;
        p.set(crate::entity::player::flags::SLEEPING, true);
    }
    f.h.advance(PERIOD);
    let first = metabolism(&f.h, a).offline_next.unwrap();
    for _ in 0..17 {
        f.h.advance(PERIOD);
    }
    let next = metabolism(&f.h, a).offline_next.unwrap();
    assert!((next - first - 1.0 - jitter).abs() < 1e-4, "{first} → {next}, jitter {jitter}");
}

/// Sleepers share one stream past the recording: who draws first is their net id's, not the ECS storage's.
#[test]
fn sleepers_draw_their_jitter_in_net_id_order() {
    #[derive(bevy_ecs::prelude::Component)]
    struct StoredLast;
    let next = |last: usize| {
        let mut f = fight();
        let both = [1, 2].map(|c| player(&f.h, c));
        let w = f.h.sim.world_mut();
        for e in both {
            let mut p = w.get_mut::<Player>(e).unwrap();
            p.owner = None;
            p.set(crate::entity::player::flags::SLEEPING, true);
        }
        // once both have a `Metabolism`, whose insert would put them back in order
        f.h.advance(PERIOD);
        f.h.sim.world_mut().entity_mut(both[last]).insert(StoredLast);
        for _ in 0..18 {
            f.h.advance(PERIOD);
        }
        both.map(|e| metabolism(&f.h, e).offline_next.unwrap())
    };
    let in_order = next(1);
    assert_ne!(in_order[0], in_order[1], "two draws");
    assert_eq!(in_order, next(0));
}

/// GetUnmountedWaterFactor against the ocean at rest: feet 1 m under the surface wet the
/// standing capsule to InverseLerp(−1, 0.8, 0) (wetness jumps to it, nothing dries it while
/// still in), and the wet core targets 34 × wetness colder; out of the water the player stays dry.
#[test]
fn standing_in_the_ocean_wets_and_chills_the_player() {
    let tick = |y: f32| {
        let mut f = fight();
        let a = player(&f.h, 1);
        let w = f.h.sim.world_mut();
        let size = w.resource::<WorldInfo>().size;
        // A sea floor 5 m down: −500 + 16219 × 3.051944e-5 × 1000.
        w.resource_mut::<WorldInfo>().height = HeightMap::new(size, 2, vec![16_219; 4]).unwrap();
        w.get_mut::<crate::entity::Transform>(a).unwrap().position.y = y;
        // Two ticks: the core moves on the wetness the previous tick left.
        for _ in 0..2 {
            edit(&mut f.h, a, |m| {
                m.since_tick = 1.0;            });
            f.h.advance(PERIOD);
        }
        metabolism(&f.h, a)
    };
    let (wet, dry) = (tick(-1.0), tick(5.0));
    close(wet.wetness.value, 1.0 / 1.8, "wetness in the sea");
    assert_eq!(dry.wetness.value, 0.0, "dry on land");
    assert!(wet.temperature.value < dry.temperature.value, "{} vs {}", wet.temperature.value, dry.temperature.value);
}
