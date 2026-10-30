//! ConVar.Admin moderation through `console::run`: who may run it, the replies, kicks, bans,
//! live promotion and chat mute.

use std::time::Duration;

use rsf_net::{ConsoleCommandC2S, Packet, Payload};

use super::harness::*;
use crate::conn::connection_mut;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::{Player, flags};
use crate::net::{ConnId, NetCommand};
use crate::users::{ServerUsers, UserGroup};

const A: u64 = 76561198000000011;
const B: u64 = 76561198000000012;

fn h_with(startup: &[String]) -> Harness {
    let startup = startup.to_vec();
    Harness::with(|c| {
        c.epoch = Some(1_800_000_000.0);
        c.startup = startup;
    })
}

fn client(h: &mut Harness, conn: u64, line: &str) -> Vec<NetCommand> {
    h.send(conn, ConsoleCommandC2S(line.into()).encode().unwrap())
}

fn replies(out: &[NetCommand], conn: u64) -> Vec<String> {
    packets(out, conn).into_iter().filter_map(|p| if let Packet::ConsoleMessage(m) = p { Some(m.0) } else { None }).collect()
}

fn lines(out: &[NetCommand], conn: u64) -> Vec<String> {
    packets(out, conn)
        .into_iter()
        .filter_map(|p| if let Packet::ConsoleCommandS2C(m) = p { Some(m.0) } else { None })
        .collect()
}

fn player_flag(h: &Harness, conn: u64, flag: i32) -> bool {
    let w = h.sim.world();
    let e = w.resource::<SubscriberIndex>().0[&ConnId(conn)];
    w.get::<Player>(e).unwrap().has(flag)
}

#[test]
fn a_banned_id_is_rejected_at_join() {
    let mut h = h_with(&[format!("banid {A} bob \"wall hacking\"")]);
    h.connect(1);
    let out = h.send(1, user_info(A).encode().unwrap());
    assert_eq!(kicked(&out, 1).as_deref(), Some("You are banned from this server (wall hacking)"));
}

#[test]
fn kick_broadcasts_then_kicks() {
    let mut h = h_with(&[]);
    h.join(1, A);
    h.join(2, B);
    assert_eq!(h.sim.console(&format!("kick {A} rude")).as_deref(), Some(format!("Kicked: player{A}").as_str()));
    let out = h.step(Vec::new());
    assert_eq!(kicked(&out, 1).as_deref(), Some("Kicked: rude"));
    let line = format!("chat.add \"2\" \"0\" \"<color=#eee>SERVER</color> Kicking player{A} (rude)\"");
    assert_eq!(lines(&out, 2), [line]);
    assert_eq!(h.sim.console("kick nobody").as_deref(), Some("Player not found"));
}

#[test]
fn ban_kicks_saves_and_takes_the_family_share_owner() {
    let mut h = h_with(&[]);
    h.join(1, A);
    connection_mut(h.sim.world_mut(), ConnId(1)).unwrap().owner_id = 76561198000000099;
    let reply = h.sim.console(&format!("ban {A} griefing 1h"));
    let want = format!("Kickbanned User for 1 hours: {A} - player{A} and also banned ownerid 76561198000000099");
    assert_eq!(reply.as_deref(), Some(want.as_str()));
    let out = h.step(Vec::new());
    assert_eq!(kicked(&out, 1).as_deref(), Some("Banned for 1 hours: griefing"));
    let mut users = h.sim.world_mut().resource_mut::<ServerUsers>();
    assert_eq!(users.get(A, 0).map(|u| (u.group, u.expiry)), Some((UserGroup::Banned, 1_800_000_000 + 3600)));
    assert_eq!(users.get(76561198000000099, 0).map(|u| (u.group, u.expiry)), Some((UserGroup::Banned, -1)));
    let again = h.sim.console(&format!("banid {A}"));
    assert_eq!(again.as_deref(), Some(format!("User {A} is already banned").as_str()));
    assert_eq!(h.sim.console(&format!("unban {A}")).as_deref(), Some(format!("Unbanned User: {A}").as_str()));
    assert_eq!(h.sim.console("unban 5").as_deref(), Some("This doesn't appear to be a 64bit steamid: 5"));
    assert_eq!(h.sim.console(&format!("ban {A} x -5")).as_deref(), Some("Player not found"));
}

#[test]
fn a_player_without_auth_level_runs_no_admin_command() {
    let mut h = h_with(&[]);
    h.join(1, A);
    let out = client(&mut h, 1, &format!("banid {B} x y"));
    assert!(replies(&out, 1).is_empty(), "PermissionDenied replies nothing");
    assert!(!crate::users::is_banned(h.sim.world_mut(), B));
}

#[test]
fn only_owners_add_owners_and_promotion_is_live() {
    let mut h = h_with(&[format!("moderatorid {A}")]);
    h.join(1, A);
    h.join(2, B);
    assert!(player_flag(&h, 1, flags::IS_ADMIN));
    let out = client(&mut h, 1, &format!("ownerid {B}"));
    assert_eq!(replies(&out, 1), ["Moderators cannot run ownerid"]);
    let out = client(&mut h, 1, &format!("moderatorid {B} bee"));
    assert_eq!(replies(&out, 1), [format!("Added moderator bee, steamid {B}")]);
    assert!(player_flag(&h, 2, flags::IS_ADMIN));
    assert_eq!(crate::conn::connection(h.sim.world(), ConnId(2)).unwrap().auth_level, 1);
    assert_eq!(h.sim.console(&format!("ownerid {A}")).as_deref(), Some(format!("Added owner unnamed, steamid {A}").as_str()));
    let out = client(&mut h, 1, &format!("removemoderator {B}"));
    assert_eq!(replies(&out, 1), [format!("Removed Moderator: {B}")]);
    assert!(!player_flag(&h, 2, flags::IS_ADMIN));
    let out = client(&mut h, 1, &format!("removeowner {B}"));
    assert_eq!(replies(&out, 1), [format!("User {B} isn't an owner")]);
}

#[test]
fn mute_drops_chat_until_the_sweep_unmutes() {
    let mut h = h_with(&[]);
    h.join(1, A);
    h.sim.console(&format!("mute {A} 2m"));
    let out = h.step(Vec::new());
    assert_eq!(lines(&out, 1), ["chat.add \"2\" \"0\" \"You have been muted for 2 minutes\""]);
    assert!(player_flag(&h, 1, flags::CHAT_MUTE));
    let list = h.sim.console("mutelist").unwrap();
    assert_eq!(list, format!("[\n  {{\n    \"SteamId\": \"{A}\",\n    \"Name\": \"player{A}\"\n  }}\n]"));
    let out = client(&mut h, 1, "chat.say hello");
    assert!(lines(&out, 1).iter().all(|l| !l.starts_with("chat.add2")), "muted chat is dropped");
    let mut seen = Vec::new();
    for _ in 0..3 {
        seen.extend(lines(&h.advance(Duration::from_secs(61)), 1));
    }
    assert!(seen.contains(&"chat.add \"2\" \"0\" \"You have been unmuted\"".to_owned()), "{seen:?}");
    assert!(!player_flag(&h, 1, flags::CHAT_MUTE));
    let out = client(&mut h, 1, "chat.say hello");
    assert!(lines(&out, 1).iter().any(|l| l.starts_with("chat.add2")));
}

#[test]
fn the_server_console_runs_status_and_say() {
    let mut h = h_with(&[]);
    h.join(1, A);
    let status = h.sim.console("status").unwrap();
    assert!(status.starts_with("hostname: My Untitled Rust Server\nversion : "), "{status}");
    assert!(status.contains(&format!("{A} \"player{A}\"")), "{status}");
    assert_eq!(h.sim.console("say hi all").as_deref(), Some(""));
    let out = h.step(Vec::new());
    assert_eq!(lines(&out, 1), ["chat.add \"2\" \"0\" \"<color=#eee>SERVER</color> hi all\""]);
    assert_eq!(h.sim.console("nosuchcommand"), None);
}
