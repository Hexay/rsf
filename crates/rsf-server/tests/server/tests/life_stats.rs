//! Life-story generic stats (`BasePlayer.LifeStoryGenericStat`) and the window pins that carry a
//! saved wound's end and a user's pre-window life story (`combat::pins`, `combat::persistence`).

use rsf_proto::Message;
use rsf_proto::generated::protobuf::{PlayerLifeStory, PlayerLifeStoryGenericStat};

use super::damage_fixture::*;
use crate::combat::wounded::{INCAPACITATED, WOUNDED};
use crate::entity::player::{Player, life};

use super::pins::load as pins;

fn stats(l: &PlayerLifeStory) -> Vec<(String, i32)> {
    l.generic_stats.iter().map(|s| (s.key.clone().unwrap_or_default(), s.value)).collect()
}

/// A downed player counts `wounded`; its death ends the life with `deaths` after it.
#[test]
fn wounding_and_death_count_into_the_ended_life() {
    let mut f = Fight::new();
    let b = f.b();
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().health = 5.0;
    f.swing(SPINE2, 1.2);
    assert!(f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED));
    f.wait(0.5); // past WoundingCausingImmortality
    crate::combat::commands::suicide(f.h.sim.world_mut(), b);
    let w = f.h.sim.world();
    assert_eq!(w.get::<Player>(b).unwrap().lifestate, life::DEAD);
    let prev = w.get::<crate::combat::state::CombatState>(b).and_then(|s| s.previous_life.clone()).unwrap();
    assert_eq!(stats(&prev)[..2], [("wounded".into(), 1), ("deaths".into(), 1)]);
}

/// A wound the window's save held ends at its pinned time: not a tick earlier.
#[test]
fn a_saved_wound_concludes_at_its_pinned_end() {
    let mut f = Fight::new();
    f.h.sim.world_mut().insert_resource(pins(r#"{"saved_wounds":{"8":2.5}}"#));
    let b = f.b();
    if let Some(mut p) = f.h.sim.world_mut().get_mut::<Player>(b) {
        p.set(WOUNDED, true);
        p.set(INCAPACITATED, true);
    }
    crate::combat::pins::resume_saved_wounds(f.h.sim.world_mut());
    f.wait(2.0);
    assert!(f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED), "still down at 2 s");
    f.wait(1.0);
    assert!(!f.h.sim.world().get::<Player>(b).unwrap().has(WOUNDED), "recovered or dead at 3 s");
}

/// ServerUpdateParallel: LifeStoryUpdate, then FinalizeTickParallel. The frame whose tick stops a
/// walk still counts at the walk's speed, once.
#[test]
fn a_recorded_frame_walks_at_the_speed_before_its_own_tick() {
    use super::harness::{Harness, tick};
    use crate::math::Vec3;
    use std::time::Duration;
    let mut h = Harness::new();
    h.join(1, 7);
    let e = crate::admin::active_players(h.sim.world())[0];
    let at = h.sim.world().get::<crate::entity::Transform>(e).unwrap().position;
    let (mut s, _) = h.wake(1, at);
    h.advance(Duration::from_millis(100));
    let w = h.sim.world_mut();
    let now = w.resource::<crate::sim::SimTime>().seconds();
    let (tt, dt) = (now.to_bits(), 0.1f32.to_bits());
    w.insert_resource(pins(&format!(
        r#"{{"clock_ticks":{{"frames":[{dt},{dt},{dt},{dt}],"frame_runs":[[0,{tt}]],"save_rt":{{"1":[{{"tt":{tt},"fi":0}}]}}}}}}"#
    )));
    w.insert_resource(crate::persist::clocks::LoadedAt { time: now, ..Default::default() });
    w.remove_resource::<crate::clocks::frames::VanillaFrames>();
    crate::entity::estimated::store(w, e, |v| v.speed = 2.0);
    let mut p = w.get_mut::<Player>(e).unwrap();
    p.model_state.flags |= crate::entity::player::model_flags::ON_GROUND;
    let life = |h: &Harness| h.sim.world().get::<Player>(e).unwrap().life_story.clone().unwrap();
    let before = life(&h);
    h.send(1, tick(&mut s, at, Vec3::ZERO));
    h.advance(Duration::from_millis(101));
    let after = life(&h);
    assert!((after.meters_walked - before.meters_walked - 0.2).abs() < 1e-5, "{} m", after.meters_walked - before.meters_walked);
    h.advance(Duration::from_millis(200));
    assert!((life(&h).seconds_alive - before.seconds_alive - 0.3).abs() < 1e-5, "the three ended frames, once each: {}", life(&h).seconds_alive - before.seconds_alive);
}

/// LifeStoryUpdate counts frames of a connected life only, from the frame after RespawnAt's; the
/// wilderness from the frame after the category is set; asleep until woken; nothing while
/// disconnected.
#[test]
fn life_seconds_count_connected_frames_only() {
    use super::harness::{Harness, NET};
    use std::time::Duration;
    let mut h = Harness::new();
    h.join(1, 7);
    let e = crate::admin::active_players(h.sim.world())[0];
    let story = |h: &Harness| h.sim.world().get::<Player>(e).unwrap().life_story.clone().unwrap();
    let s = story(&h);
    assert_eq!(s.seconds_alive, NET.as_secs_f32());
    assert_eq!((s.seconds_wilderness, s.seconds_sleeping), (0.0, s.seconds_alive));
    h.advance(Duration::from_millis(250));
    let s = story(&h);
    assert_eq!((s.seconds_alive, s.seconds_wilderness), (NET.as_secs_f32() + 0.25, 0.25));
    assert_eq!((s.seconds_sleeping, s.meters_walked), (s.seconds_alive, 0.0));
    h.disconnect(1);
    h.advance(Duration::from_secs(5));
    assert_eq!(story(&h).seconds_alive, s.seconds_alive, "a disconnected sleeper's life stands still");
}

/// A user that died before the window rejoins with the life story vanilla's death screen showed.
#[test]
fn a_pinned_previous_life_story_is_the_users_last() {
    let story = PlayerLifeStory {
        generic_stats: vec![PlayerLifeStoryGenericStat { key: Some("item_drop".into()), value: 2 }],
        time_died: 1_793_793_940,
        ..Default::default()
    };
    let hex: String = story.to_bytes().unwrap().iter().map(|b| format!("{b:02x}")).collect();
    let mut f = Fight::new();
    let json = format!(r#"{{"previous_lives":[8],"previous_life_stories":{{"8":"{hex}"}}}}"#);
    f.h.sim.world_mut().insert_resource(pins(&json));
    let got = crate::combat::persistence::last_life_story(f.h.sim.world(), 8).unwrap();
    assert_eq!((stats(&got), got.time_died), (vec![("item_drop".into(), 2)], 1_793_793_940));
}
