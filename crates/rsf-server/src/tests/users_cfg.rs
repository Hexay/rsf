//! `ServerUsers`' cfg files (ServerUsers.Load / Save) and lazy expiry.

use std::path::PathBuf;
use std::time::Duration;

use rsf_net::Payload;

use super::harness::*;
use crate::users::{ServerUsers, UserGroup};

const EPOCH: f64 = 1_800_000_000.0;
const BANS: &str = "banid 76561198000000004 \"cheater\" \"aimbot\" -1\r\n\
                    banid 76561198000000005 \"temp\" \"spam\" 4102444800\r\n";
const USERS: &str = "ownerid 76561198000000001 \"Owner \\\"Q\\\" Name\" \"note\"\r\n\
                     moderatorid 76561198000000002 \"mod\" \"no reason\"\r\n\
                     skipqueueid 76561198000000003 \"sq\" \"vip\"\r\n";

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("rsf-users-{}-{name}", std::process::id()));
    _ = std::fs::remove_dir_all(&d);
    d
}

fn group(h: &mut Harness, id: u64) -> UserGroup {
    crate::users::group_of(h.sim.world_mut(), id)
}

#[test]
fn vanilla_files_load_and_save_back_byte_for_byte() {
    let d = dir("roundtrip");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("bans.cfg"), BANS).unwrap();
    std::fs::write(d.join("users.cfg"), format!("# comment\n\n{USERS}")).unwrap();
    let mut h = Harness::with(|c| {
        c.cfg_dir = Some(d.clone());
        c.epoch = Some(EPOCH);
    });
    assert_eq!(group(&mut h, 76561198000000001), UserGroup::Owner);
    assert_eq!(group(&mut h, 76561198000000002), UserGroup::Moderator);
    assert_eq!(group(&mut h, 76561198000000003), UserGroup::SkipQueue);
    assert_eq!(group(&mut h, 76561198000000005), UserGroup::Banned);
    let w = h.sim.world_mut();
    let mut users = w.resource_mut::<ServerUsers>();
    assert_eq!(users.get(76561198000000001, 0).unwrap().username, "Owner \"Q\" Name");
    assert_eq!(users.get(76561198000000005, 0).unwrap().expiry, 4_102_444_800);
    assert_eq!(h.sim.console("server.writecfg").as_deref(), Some("Config Saved"));
    assert_eq!(std::fs::read_to_string(d.join("bans.cfg")).unwrap(), BANS);
    assert_eq!(std::fs::read_to_string(d.join("users.cfg")).unwrap(), USERS);
    _ = std::fs::remove_dir_all(&d);
}

#[test]
fn saving_commands_write_and_others_do_not() {
    let d = dir("saves");
    let mut h = Harness::with(|c| c.cfg_dir = Some(d.clone()));
    h.sim.console("banid 76561198000000007 bob reason");
    assert!(!d.join("bans.cfg").exists(), "banid does not save");
    h.sim.console("moderatorid 76561198000000008 \"line\nbreak\" x");
    assert_eq!(
        std::fs::read_to_string(d.join("users.cfg")).unwrap(),
        "moderatorid 76561198000000008 \"linebreak\" \"x\"\r\n"
    );
    assert_eq!(
        std::fs::read_to_string(d.join("bans.cfg")).unwrap(),
        "banid 76561198000000007 \"bob\" \"reason\" -1\r\n"
    );
    _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_timed_ban_rejects_until_it_expires() {
    let mut h = Harness::with(|c| c.epoch = Some(EPOCH));
    let id = 76561198000000009;
    let reply = h.sim.console(&format!("banid {id} bob spam 2s"));
    assert_eq!(reply.as_deref(), Some(format!("Banned User for 2 seconds: {id} - \"bob\" for \"spam\"").as_str()));
    h.connect(1);
    let out = h.send(1, user_info(id).encode().unwrap());
    assert_eq!(kicked(&out, 1).as_deref(), Some("You are banned from this server for 2 seconds (spam)"));
    h.advance(Duration::from_secs(3));
    assert!(!crate::users::is_banned(h.sim.world_mut(), id));
    assert!(h.sim.world().resource::<ServerUsers>().all(UserGroup::Banned, 0).next().is_none(), "dropped on lookup");
    h.connect(2);
    let out = h.send(2, user_info(id).encode().unwrap());
    assert_eq!(kicked(&out, 2), None);
}
