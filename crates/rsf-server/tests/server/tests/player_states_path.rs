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
