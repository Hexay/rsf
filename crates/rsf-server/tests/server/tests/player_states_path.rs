//! Where `player.states.289.db` is opened.

use std::path::{Path, PathBuf};

use super::harness::Harness;

const FILE: &str = "player.states.289.db";

fn root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rsf-states-path-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("server/id/cfg")).unwrap();
    dir
}

fn boot(cfg_dir: Option<&Path>, states: Option<PathBuf>) {
    Harness::with(|c| {
        c.cfg_dir = cfg_dir.map(Path::to_owned);
        c.blueprints.db = Some(None);
        c.clans.db = Some(None);
        c.player_states = states.map(Some);
    });
}

#[test]
fn it_lies_beside_the_cfg_dir_and_nowhere_without_one() {
    let dir = root("own");
    boot(None, None);
    assert!(!Path::new(FILE).exists());
    boot(Some(&dir.join("server/id/cfg")), None);
    assert!(dir.join("server/id").join(FILE).exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_game_install_is_never_written_to() {
    let dir = root("install");
    std::fs::create_dir(dir.join("RustDedicated_Data")).unwrap();
    boot(Some(&dir.join("server/id/cfg")), None);
    assert!(!dir.join("server/id").join(FILE).exists());
    boot(None, Some(dir.join(FILE)));
    assert!(!dir.join(FILE).exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// The other files of `server/<identity>`, at their default places: blueprints, clans, and the users an admin command saves.
#[test]
fn blueprints_clans_and_users_stay_out_of_a_game_install_too() {
    for (install, written) in [(false, true), (true, false)] {
        let dir = root(if install { "all-install" } else { "all-own" });
        if install {
            std::fs::create_dir(dir.join("RustDedicated_Data")).unwrap();
        }
        let cfg = dir.join("server/id/cfg");
        let mut h = Harness::with(|c| {
            c.cfg_dir = Some(cfg.clone());
            c.clans.enabled = true;
        });
        crate::console::run_file(h.sim.world_mut(), r#"moderatorid 76561190000000007 "someone" "a note""#);
        crate::users::cfg::save(h.sim.world_mut());
        drop(h);
        let files = ["player.blueprints.18.db", "clans.289.db", FILE, "cfg/users.cfg", "cfg/bans.cfg"];
        for f in files {
            assert_eq!(dir.join("server/id").join(f).exists(), written, "{f}, install {install}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
