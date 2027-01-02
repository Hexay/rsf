//! The fisherman's mission through the conversation RPCs.

use std::path::PathBuf;

use crate::config::ServerConfig;
use crate::entity::player::Player;
use crate::npc::talking::{SERVER_BEGIN_TALKING, SERVER_REWARD_CHOICE_SELECTED};
use serde_json::json;

use super::missions_fixture::*;

#[test]
fn the_fisherman_assigns_his_mission_once_through_the_conversation() {
    let Some(mut t) = Talk::new(None) else { return };
    assert_eq!((t.saved().active_mission, t.saved().missions.len()), (-1, 0));
    t.rpc(SERVER_BEGIN_TALKING, &[]);
    let out = t.press(3, 0);
    assert_eq!(sent(&out), Some((1, 0)));
    let saved = t.saved();
    assert_eq!((saved.active_mission, saved.missions.len()), (0, 1));
    assert_eq!((saved.missions[0].mission_id, saved.missions[0].mission_status), (TACKLE, 1));
    assert_eq!(saved.missions[0].instance_data.as_ref().unwrap().objective_statuses.len(), 3);
    t.press(3, 0);
    assert_eq!(t.saved().missions.len(), 1);
}

#[test]
fn abandoning_fails_the_mission_and_starts_its_cooldown() {
    let Some(mut t) = Talk::new(None) else { return };
    t.accept();
    let out = t.console("player.abandonmission");
    assert_eq!(rpc_args(&out, FAILED), [[TACKLE.to_le_bytes(), 3i32.to_le_bytes()].concat()]);
    assert_eq!(sent(&out), Some((3, -1)));
    t.accept();
    assert_eq!(t.saved().missions[0].mission_status, 3);
    let me = t.me;
    let mut p = t.h.sim.world_mut().get_mut::<Player>(me).unwrap();
    p.missions.accepted[0].end_time_utc_seconds -= 301;
    t.accept();
    assert_eq!(t.saved().missions[0].mission_status, 1);
}

#[test]
fn returning_the_tackle_completes_the_mission_and_gives_the_rewards() {
    let Some(mut t) = Talk::new(Some(150)) else { return };
    t.accept();
    assert_eq!(t.done(), [false, false, false]);
    t.find_the_tackle();
    assert_eq!(t.done(), [true, true, false]);
    let out = t.rpc(SERVER_BEGIN_TALKING, &[]);
    assert_eq!((t.amount(TACKLE_ITEM), t.amount(PRIZE)), (0, 450));
    assert_eq!(rpc_args(&out, COMPLETE), [TACKLE.to_le_bytes()]);
    assert_eq!(sent(&out), Some((4, -1)));
    let lines = lines(&out);
    assert!(lines.iter().any(|l| l.contains("You have completed the mission : Tackle the day")), "{lines:?}");
    let notes: Vec<_> = lines.iter().filter(|l| l.starts_with(&format!(r#"note.inv "{PRIZE}""#))).collect();
    assert_eq!(notes.len(), 6, "each reward of 150 as 100 and 50: {notes:?}");
    // index, no speech node, "completed", no response states
    let start = rpc_args(&out, START);
    assert_eq!((start.len(), &start[0][4..]), (1, [&(-1i32).to_le_bytes()[..], &[1]].concat().as_slice()));
    assert!(rpc_args(&out, STATES).is_empty());
    t.accept();
    assert_eq!(t.saved().missions[0].mission_status, 4, "one hour of cooldown");
}

#[test]
fn the_dumped_rewards_are_a_rod_grubs_and_a_tea() {
    let Some(rewards) = dumped_rewards() else { return };
    let Some(content) = content_with(|m| m["defaultRewardChoices"] = rewards) else { return };
    let mut t = Talk::on(content, |_| {});
    t.accept();
    t.find_the_tackle();
    let out = t.rpc(SERVER_BEGIN_TALKING, &[]);
    assert_eq!(rpc_args(&out, COMPLETE), [TACKLE.to_le_bytes()]);
    assert_eq!(REWARDS.map(|r| t.amount(r.0)), REWARDS.map(|r| r.2));
}

#[test]
fn an_undumped_reward_keeps_the_tackle_and_the_mission() {
    let Some(mut t) = Talk::new(None) else { return };
    t.accept();
    t.find_the_tackle();
    let out = t.rpc(SERVER_BEGIN_TALKING, &[]);
    assert!(lines(&out).iter().any(|l| l.contains("failed_check_rewards_space")), "{:?}", lines(&out));
    assert_eq!((t.amount(TACKLE_ITEM), t.saved().missions[0].mission_status), (1, 1));
}

#[test]
fn the_reward_chosen_is_given_once() {
    let prize = |n: f32| json!({"rewards": [{"RewardType": "Item", "Item": {"itemDef": "item:test.prize", "amount": n, "isBP": false}}]});
    let Some(content) = content_with(|m| m["defaultRewardChoices"] = json!([prize(3.0), prize(7.0)])) else { return };
    let mut t = Talk::on(content, |_| {});
    t.accept();
    let choose = |t: &mut Talk, mission: u32, choice: i32| {
        t.think();
        t.rpc(SERVER_REWARD_CHOICE_SELECTED, &[mission.to_le_bytes(), choice.to_le_bytes()].concat());
        t.amount(PRIZE)
    };
    assert_eq!(choose(&mut t, TACKLE, 1), 0, "not done yet");
    t.find_the_tackle();
    t.rpc(SERVER_BEGIN_TALKING, &[]);
    assert_eq!(t.amount(PRIZE), 0, "two choices: none given by itself");
    assert_eq!(choose(&mut t, 1, 1), 0, "no such mission");
    assert_eq!(choose(&mut t, TACKLE, 1), 7);
    assert_eq!(choose(&mut t, TACKLE, 0), 7);
}

#[test]
fn the_mission_is_still_there_after_a_restart_and_fails_on_a_disconnect() {
    let file: PathBuf = std::env::temp_dir().join(format!("rsf-player-states-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let cfg = |c: &mut ServerConfig| {
        c.epoch = Some(1_798_000_000.0);
        c.player_states = Some(Some(file.clone()));
    };
    let Some(first) = content(None) else { return };
    let mut t = Talk::on(first, cfg);
    t.accept();
    t.think();
    let before = t.saved();
    crate::persist::player_states::save_player_states(t.h.sim.world_mut());
    drop(t);
    let mut t = Talk::on(content(None).unwrap(), cfg);
    let after = t.saved();
    assert_eq!((after.active_mission, &after.missions), (0, &before.missions));
    t.h.disconnect(1);
    assert_eq!((t.saved().active_mission, t.saved().missions[0].mission_status), (-1, 3));
    drop(t);
    std::fs::remove_file(&file).unwrap();
}
