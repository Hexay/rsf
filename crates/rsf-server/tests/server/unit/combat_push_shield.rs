use bevy_ecs::world::World;
use rsf_server::combat::shield_port::{Attacker, process_angle_based_shield_detection};
use rsf_server::entity::antihack::AntiHack;
use rsf_server::entity::player_misc::add_temp_speed_hack_budget;

/// `AddTempSpeedHackBudget(5, 2)` (DoPush's): `ExtraSpeed = 5 / 2`, `ExtraSpeedTime = 2`; an
/// uncached entity (no AntiHack) is untouched.
#[test]
fn temp_speed_hack_budget_sets_extra_speed() {
    let mut w = World::new();
    let e = w.spawn(AntiHack { state: rsf_antihack::AntiHackState::new(rsf_physics::v3(0.0, 0.0, 0.0)), model_flags: 0, cached: Default::default() }).id();
    let bare = w.spawn_empty().id();
    add_temp_speed_hack_budget(&mut w, e, 5.0, 2.0);
    add_temp_speed_hack_budget(&mut w, bare, 5.0, 2.0);
    let s = w.get::<AntiHack>(e).map(|a| a.state.speed).unwrap_or_default();
    assert_eq!((s.extra_speed, s.extra_speed_time), (2.5, 2.0));
}

/// `ToNonNpcPlayer` fails first: no shield test on a non-player.
#[test]
fn shield_test_skips_non_players() {
    let mut w = World::new();
    let t = w.spawn_empty().id();
    let entity = w.spawn_empty().id();
    let a = Attacker { entity, position: [0.0, 0.0, 1.0], rotation: [0.0, 0.0, 0.0, 1.0] };
    assert!(!process_angle_based_shield_detection(&mut w, t, 10.0, 0, a));
}
