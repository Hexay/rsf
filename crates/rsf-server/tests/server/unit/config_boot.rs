//! `config::boot`: serverauto.cfg and server.cfg at boot. `servercfg/` holds the files a vanilla 26139947
//! booted with and the serverauto.cfg it wrote. Every folder is a temporary one.

use std::path::{Path, PathBuf};

use rsf_server::ServerConfig;
use rsf_server::config::boot::init_config;
use rsf_server::conn::convar_index::{ServerIndex, auto_correct_tags};
use rsf_server::conn::convars::ConsoleVars;
use rsf_server::console::cfg_files::{read_all_text, read_cfg, write_all_text};
use rsf_server::item_physics::live_physx::off_if_unusable;

const TRUTH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/truth/26139947");
const VANILLA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/server/servercfg");

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dir(name: &str) -> Dir {
    let d = std::env::temp_dir().join(format!("rsf-servercfg-{}-{name}", std::process::id()));
    _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    Dir(d)
}

const VARS: &str = r#"[
 {"fullName":"server.pve","current":"True","defaultValue":"False","type":"Boolean","flags":["ServerAdmin"],"variable":true,"source":"ConVar.Server.pve"},
 {"fullName":"server.maxplayers","current":"9","defaultValue":"500","type":"Int32","flags":["ServerAdmin"],"variable":true,"source":"ConVar.Server.maxplayers"},
 {"fullName":"server.motd","current":"","defaultValue":"","type":"String","flags":["ServerAdmin","Saved","Replicated"],"variable":true,"source":"ConVar.Server.motd"},
 {"fullName":"server.server_id","current":"extracted","defaultValue":"","type":"String","flags":["ServerAdmin","Saved"],"variable":true,"source":"ConVar.Server.server_id"},
 {"fullName":"server.savebackupcount","current":"2","defaultValue":"2","type":"Int32","flags":["ServerAdmin","Saved"],"variable":true,"source":"ConVar.Server.saveBackupCount"},
 {"fullName":"env.time","current":"1","defaultValue":"12","type":"Single","flags":["ServerAdmin"],"variable":true,"source":"ConVar.Env.time"},
 {"fullName":"bear.population","current":"2","defaultValue":"2","type":"Single","flags":["ServerAdmin"],"variable":true,"source":"Bear.Population"},
 {"fullName":"global.ownerid","current":null,"type":"","flags":["ServerAdmin"],"variable":false,"source":"ConVar.Admin.ownerid"},
 {"fullName":"global.nothere","current":null,"type":"","flags":["ServerAdmin"],"variable":false,"source":"ConVar.Admin.nothere"}
]"#;

/// A boot over synthetic variables, with `cfg` holding the cfg folder's files.
fn boot(d: &Dir, files: &[(&str, &str)], args: &[&str]) -> ServerConfig {
    let truth = d.0.join("truth");
    std::fs::create_dir_all(&truth).unwrap();
    std::fs::write(truth.join("convars.json"), VARS).unwrap();
    let cfg = d.0.join("cfg");
    for (name, text) in files {
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(cfg.join(name), text).unwrap();
    }
    init(&truth, &cfg, args)
}

fn init(truth: &Path, cfg: &Path, args: &[&str]) -> ServerConfig {
    let base = ["+rsf.map", "m.map", "+rsf.truth", truth.to_str().unwrap(), "+rsf.cfgdir", cfg.to_str().unwrap()];
    init_config(base.iter().chain(args).map(|s| (*s).to_owned()).collect()).unwrap()
}

/// What the world's `ConsoleVars` gets for `name`.
fn var<'a>(c: &'a ServerConfig, name: &str) -> Option<&'a str> {
    c.convars.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

const ID: (&str, &str) = ("server.server_id", "abc");

#[test]
fn command_line_beats_server_cfg_beats_serverauto() {
    let line = |n: &str| format!("server.maxplayers {n}\nserver.server_id abc\n");
    for auto in [false, true] {
        for file in [false, true] {
            for cmd in [false, true] {
                let d = dir(&format!("order-{auto}{file}{cmd}"));
                let (a, f) = (line("11"), line("22"));
                let files: Vec<(&str, &str)> =
                    [(auto, ("serverauto.cfg", a.as_str())), (file, ("server.cfg", f.as_str()))].into_iter().filter(|x| x.0).map(|x| x.1).collect();
                let c = boot(&d, &files, if cmd { &["+server.maxplayers", "33"] } else { &[] });
                let want = if cmd { 33 } else if file { 22 } else if auto { 11 } else { 500 };
                assert_eq!(c.max_players, want, "auto {auto} file {file} cmd {cmd}");
                let seen = var(&c, "server.maxplayers").map(str::to_owned);
                assert_eq!(seen, (auto || file || cmd).then(|| want.to_string()));
            }
        }
    }
}

/// Vanilla's `+x` on a replicated variable runs as the client's and sets nothing.
#[test]
fn a_file_beats_the_command_line_for_a_replicated_variable() {
    let c = boot(&dir("replicated"), &[("server.cfg", "server.motd file\n")], &["+server.motd", "cmd"]);
    assert_eq!(var(&c, "server.motd"), Some("file"));
}

#[test]
fn each_kind_of_line() {
    let text = "\u{feff}server.pve yes # on\r\n# server.maxplayers 1\r\n// server.maxplayers 2\r\n\r\n  \t\r\nmaxplayers 44\n\
                SERVER.MOTD \"a \\\"b\\\" c\"\nenv.time 5\nnosuch.setting 1\nrcon.password hunter2\nnothere\nserver.readcfg\n\
                server.savebackupcount\nbear.population 0.5\nownerid 76561198000000011 \"n\"";
    let c = boot(&dir("lines"), &[("server.cfg", text)], &[]);
    assert!(c.decay.pve);
    assert_eq!((c.max_players, var(&c, "server.maxplayers")), (44, Some("44")), "a bare name is any class's");
    assert_eq!(var(&c, "server.motd"), Some("a \"b\" c"));
    assert_eq!(var(&c, "bear.population"), Some("0.5"), "in time for the spawn populations");
    for skipped in ["env.time", "nosuch.setting", "rcon.password", "server.savebackupcount"] {
        assert_eq!(var(&c, skipped), None, "{skipped}");
    }
    assert_eq!(c.startup, ["global.ownerid 76561198000000011 \"n\""]);
}

#[test]
fn a_value_out_of_range_does_not_stop_the_boot() {
    let c = boot(&dir("range"), &[("server.cfg", "server.maxplayers -4\nserver.pve true\n")], &[]);
    assert_eq!((c.max_players, c.decay.pve), (500, true));
}

#[test]
fn no_folder_gets_an_id_and_serverauto_and_keeps_both() {
    let d = dir("fresh");
    let c = boot(&d, &[], &[]);
    let id = var(&c, ID.0).unwrap().to_owned();
    assert_eq!((id.len(), id.as_bytes()[12]), (32, b'4'), "a version 4 Guid, never the extraction's");
    let auto = std::fs::read_to_string(d.0.join("cfg/serverauto.cfg")).unwrap();
    assert_eq!(auto, format!("server.motd \"\"\nserver.savebackupcount \"2\"\nserver.server_id \"{id}\"\n"));
    assert!(!d.0.join("cfg/server.cfg").exists());
    assert_eq!(var(&boot(&d, &[], &[]), ID.0), Some(id.as_str()));
    assert_eq!(std::fs::read_to_string(d.0.join("cfg/serverauto.cfg")).unwrap(), auto);
}

#[test]
fn serverauto_with_an_id_is_not_rewritten() {
    let d = dir("kept");
    let text = "# mine\nserver.server_id \"abc\"\nold.setting 1\n";
    assert_eq!(var(&boot(&d, &[("serverauto.cfg", text)], &[]), ID.0), Some("abc"));
    assert_eq!(std::fs::read_to_string(d.0.join("cfg/serverauto.cfg")).unwrap(), text);
}

/// `rsf.physx`, its rides, its thrown bodies.
fn physx(c: &ServerConfig) -> [bool; 3] {
    [c.physx, c.physx_rides, c.physx_thrown]
}

fn live_args(more: &[&str]) -> Vec<String> {
    let base = ["+rsf.map", "m.map", "+rsf.cfgdir", "none", "+rsf.truth", "/nonexistent"];
    base.iter().chain(more).map(|s| (*s).to_owned()).collect()
}

#[test]
fn a_live_server_has_physx_on_unless_told_not_to() {
    let live = cfg!(feature = "physx");
    assert_eq!(physx(&init_config(live_args(&[])).unwrap()), [live; 3]);
    assert_eq!(physx(&init_config(live_args(&["+rsf.physx", "0"])).unwrap()), [false, live, live]);
    assert_eq!(physx(&init_config(live_args(&["+rsf.physx.thrown", "0"])).unwrap()), [live, live, false]);
    assert_eq!(physx(&ServerConfig::from_args(live_args(&[])).unwrap()), [false; 3], "a replay's or a test's config");
}

#[test]
fn server_cfg_turns_physx_off_and_the_command_line_wins_over_it() {
    let live = cfg!(feature = "physx");
    let d = dir("physx");
    assert_eq!(physx(&boot(&d, &[], &[])), [live; 3], "an empty cfg folder");
    let off = [("server.cfg", "rsf.physx 0\nRSF.PHYSX.RIDES \"false\"\n")];
    assert_eq!(physx(&boot(&d, &off, &[])), [false, false, live]);
    assert_eq!(physx(&boot(&d, &off, &["+rsf.physx.rides", "1"])), [false, true, live]);
    let bad = [("server.cfg", "rsf.physx\nrsf.physx.rides maybe\nserver.pve true\n")];
    let c = boot(&d, &bad, &[]);
    assert_eq!((physx(&c), c.decay.pve), ([live; 3], true), "a bad line changes nothing");
}

/// The layer matrix comes from the player's install (truth layers.json).
#[test]
fn where_physx_cannot_run_the_server_starts_without_it() {
    for more in [&[][..], &["+rsf.colliders", "none"]] {
        let mut c = init_config(live_args(more)).unwrap();
        (c.physx, c.physx_rides, c.physx_thrown) = (true, true, true);
        off_if_unusable(&mut c);
        assert_eq!(physx(&c), [false; 3]);
    }
}

#[test]
#[ignore = "needs out/truth/26139947"]
fn where_physx_can_run_it_stays_on() {
    let mut c = init_config(live_args(&["+rsf.truth", TRUTH])).unwrap();
    off_if_unusable(&mut c);
    assert_eq!(physx(&c), [cfg!(feature = "physx"); 3]);
}

#[test]
fn no_cfg_folder_reads_nothing() {
    let c = init_config(["+rsf.map", "m.map", "+rsf.cfgdir", "none", "+rsf.truth", "/nonexistent"].map(String::from).to_vec()).unwrap();
    assert_eq!((c.cfg_dir, c.convars.len()), (None, 0));
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_is_neither_used_nor_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let d = dir("unreadable");
    let auto = d.0.join("cfg/serverauto.cfg");
    let files = [("serverauto.cfg", "server.maxplayers 11\n"), ("server.cfg", "server.maxplayers 22\n")];
    std::fs::create_dir_all(d.0.join("cfg")).unwrap();
    std::fs::write(&auto, files[0].1).unwrap();
    std::fs::set_permissions(&auto, PermissionsExt::from_mode(0o000)).unwrap();
    if std::fs::read(&auto).is_ok() {
        return; // root reads everything
    }
    let c = boot(&d, &files[1..], &[]);
    assert_eq!(c.max_players, 500, "vanilla's readcfg ends at the exception");
    std::fs::set_permissions(&auto, PermissionsExt::from_mode(0o644)).unwrap();
    assert_eq!(std::fs::read_to_string(&auto).unwrap(), files[0].1);
}

#[cfg(unix)]
#[test]
fn write_keeps_a_symlink_the_mode_and_no_temporary_file() {
    use std::os::unix::fs::PermissionsExt;
    let d = dir("write");
    let (real, link) = (d.0.join("real.cfg"), d.0.join("link.cfg"));
    std::fs::write(&real, "old").unwrap();
    std::fs::set_permissions(&real, PermissionsExt::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    write_all_text(&link, "new").unwrap();
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "new");
    assert!(link.is_symlink());
    assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::read_dir(&d.0).unwrap().count(), 2);
}

#[test]
fn encodings() {
    let d = dir("encodings");
    let p = d.0.join("f.cfg");
    let read = |b: &[u8]| {
        std::fs::write(&p, b).unwrap();
        read_all_text(&p).unwrap().unwrap()
    };
    assert_eq!(read(b"\xef\xbb\xbfa\xffb"), "a\u{fffd}b");
    assert_eq!(read(b"\xff\xfea\0\n\0"), "a\n");
    assert_eq!(read(b"\xfe\xff\0a"), "a");
    assert_eq!(read_all_text(&d.0.join("none")).unwrap(), None);
    assert_eq!(read_cfg(&d.0.join("made/cfg"), |_, _| panic!("no file")).unwrap(), "Server Config Loaded");
}

#[test]
fn tags_are_vanillas() {
    assert_eq!(auto_correct_tags("autotag", false), "");
    assert_eq!(auto_correct_tags(" eu,PVE , weekly,monthly,vanilla", false), "monthly,vanilla,EU,pve");
    assert_eq!(auto_correct_tags("pve,eu", true), "EU");
    assert_eq!(auto_correct_tags("tut,builds,eu,training,vanilla,weekly", false), "weekly,vanilla,training,builds");
}

#[test]
fn a_bare_name_finds_the_first_class() {
    let i = ServerIndex::new([("b.x", "B.x"), ("a.x", "a.X"), ("global.y", "Z.y"), ("c.y", "C.y")].into_iter());
    assert_eq!(i.find("global.x", true), Some("a.x"));
    assert_eq!(i.find("global.x", false), None);
    assert_eq!(i.find("global.y", true), Some("global.y"));
    assert_eq!(i.find("c.z", true), None);
}

/// The vanilla run: same files, same command line, the same serverauto.cfg but for the random id.
#[test]
fn vanilla_boot_writes_the_same_serverauto() {
    let truth = Path::new(TRUTH);
    let Ok(json) = std::fs::read_to_string(truth.join("convars.json")) else { return };
    let d = dir("vanilla");
    for (from, to) in [("planted-serverauto.cfg", "serverauto.cfg"), ("server.cfg", "server.cfg")] {
        std::fs::copy(format!("{VANILLA}/{from}"), d.0.join(to)).unwrap();
    }
    let args = [
        "+server.ip", "127.0.0.1", "+server.identity", "cfgtest", "+server.seed", "12345", "+server.worldsize", "1000", "+server.tags",
        "cmdtag", "+decay.upgrade_metal_cost_multiplier", "9", "+server.bag_quota_item_amount", "true",
    ];
    let c = init(truth, &d.0, &args);
    let lines = |t: &str| -> Vec<String> { t.lines().filter(|l| !l.starts_with("server.server_id ")).map(str::to_owned).collect() };
    let want = std::fs::read_to_string(format!("{VANILLA}/written-serverauto.cfg")).unwrap();
    let got = std::fs::read_to_string(d.0.join("serverauto.cfg")).unwrap();
    assert_eq!(lines(&got).len(), 413);
    for (g, w) in lines(&got).iter().zip(&lines(&want)) {
        assert_eq!(g, w);
    }
    assert_eq!((got.lines().count(), got.ends_with('\n')), (want.lines().count(), want.ends_with('\n')));
    // the live values vanilla answered over RCON after this boot
    let mut vars = ConsoleVars::from_json(&json).unwrap();
    for (k, v) in &c.convars {
        vars.set(k, v);
    }
    for (name, value) in [
        ("server.hostname", "Café \"Q\" Server"),
        ("server.tags", ""),
        ("server.seed", "12345"),
        ("server.maxplayers", "33"),
        ("server.pve", "True"),
        ("server.saveinterval", "1234"),
        ("server.planttick", "0"),
        ("server.bag_quota_item_amount", "False"),
        ("decay.upgrade_metal_cost_multiplier", "5"),
        ("weather.rain_chance", "0.08"),
        ("bear.population", "0"),
        ("heli.guns", "0"),
    ] {
        assert_eq!(vars.get(name), Some(value), "{name}");
    }
    assert_eq!((c.hostname.as_str(), c.max_players, c.seed, c.save_interval), ("Café \"Q\" Server", 33, Some(12345), 1234));
}
