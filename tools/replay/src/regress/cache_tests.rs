use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::*;

fn part(vars: &[(&str, &str)]) -> String {
    env_part(vars.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))))
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        Self(std::env::temp_dir().join(format!("rsf-cache-{tag}-{}", std::process::id())))
    }

    fn w(&self, rel: &str, body: &str) -> Result<(), String> {
        let p = self.0.join(rel);
        let dir = p.parent().ok_or("no parent")?;
        std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&p, body)).map_err(|e| format!("{}: {e}", p.display()))
    }

    /// Same size, mtime put back: only ctime moves (`cp -p`, an install). The sleep outlasts a coarse ctime tick.
    fn rewrite_keeping_mtime(&self, rel: &str, body: &str) -> Result<(), String> {
        let p = self.0.join(rel);
        let mtime = std::fs::metadata(&p).and_then(|m| m.modified()).map_err(|e| e.to_string())?;
        std::thread::sleep(std::time::Duration::from_millis(20));
        self.w(rel, body)?;
        std::fs::File::options().write(true).open(&p).and_then(|f| f.set_modified(mtime)).map_err(|e| e.to_string())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Seen(Vec<String>);

impl Seen {
    fn changed(&mut self, what: &str, k: String) {
        assert!(!self.0.contains(&k), "{what} did not change the key");
        self.0.push(k);
    }

    fn last(&self) -> &str {
        self.0.last().map_or("", String::as_str)
    }
}

/// tools/ab-bytes.sh skips an A replay on a key match, so every input must move the key.
#[test]
fn binary_bakes_named_paths_data_and_env_each_change_the_key_and_entries_do_not() -> Result<(), String> {
    let s = Scratch::new("global");
    for (rel, body) in [("bin/replay", "exe"), ("out/truth/t.bin", "t"), ("stage/truth/t.bin", "s"), ("data/pins.toml", "p"), ("data/regress/e.toml", "e")] {
        s.w(rel, body)?;
    }
    let exe = s.0.join("bin/replay");
    let named = [PathBuf::from("stage/truth")];
    let key = |env: &str| inputs(&s.0, &exe, &named, env);
    let mut seen = Seen(vec![key("")?]);
    s.w("bin/replay", "exe2")?;
    seen.changed("binary", key("")?);
    s.w("out/truth/t.bin", "t-longer")?;
    seen.changed("bake", key("")?);
    s.rewrite_keeping_mtime("out/truth/t.bin", "T-longer")?;
    seen.changed("a bake rewritten with its size and mtime", key("")?);
    s.rewrite_keeping_mtime("stage/truth/t.bin", "S")?;
    seen.changed("a file under an env-named path", key("")?);
    s.w("data/pins.toml", "p2")?;
    seen.changed("data/", key("")?);
    seen.changed("env", key("RSF_LIVE_CRITTERS=\"1\"\n")?);
    let last = key("")?;
    s.w("data/regress/e.toml", "e2")?;
    assert_eq!(last, key("")?, "an entry toml is keyed per entry, not globally");
    s.w(UNREAD, "# why\ndata/repro/\n")?;
    let last = key("")?;
    s.w("data/repro/x.txt", "r")?;
    assert_eq!(last, key("")?, "an UNREAD path is not keyed");
    s.w("data/reprox.txt", "r")?;
    seen.changed("a path merely prefixed by an UNREAD one", key("")?);
    Ok(())
}

/// An agent's notes beside a bake (`out/physics/buoy/prove.log`, written while its proof ran) once moved every key.
#[test]
fn scratch_beside_a_bake_does_not_change_the_key_and_the_build_dirs_do() -> Result<(), String> {
    let s = Scratch::new("scratch");
    for (rel, body) in [("bin/replay", "exe"), ("out/physics/26139947/colliders5.bin", "c"), ("out/nav/m.navmesh", "n")] {
        s.w(rel, body)?;
    }
    let exe = s.0.join("bin/replay");
    let key = || inputs(&s.0, &exe, &[], "");
    let mut seen = Seen(vec![key()?]);
    s.w("out/physics/buoy/prove.log", "line")?;
    s.w("out/truth/farming-plants/plants.json", "p")?;
    assert_eq!(seen.last(), key()?, "a non-build dir under a bake root is not keyed");
    s.w("out/physics/26139947/colliders5.bin", "c2")?;
    seen.changed("a build dir's file", key()?);
    s.w("out/physics/top.bin", "t")?;
    seen.changed("a file right under a bake root", key()?);
    s.w("out/nav/m.navmesh", "n2")?;
    seen.changed("a navmesh", key()?);
    Ok(())
}

fn entry(colliders: &Path, extra: &str) -> Result<Entry, String> {
    let text = format!(
        "note = \"n\"\nsource = \"s\"\n[replay]\nfrom_mark = \"a\"\nto_mark = \"b\"\nmap = \"m.map\"\nmoderators = []\n\
         colliders = {:?}\n{extra}[files]\n\"tap.jsonl\" = \"x\"\n[expect]\nmax_differ = 1\nmax_unmapped = 0\nmax_kicked = 0\n\
         max_unequal_probes = 0\nmax_payload_diffs = 5\n",
        colliders.display()
    );
    toml::from_str(&text).map_err(|e| e.to_string())
}

#[test]
fn replay_section_unpinned_store_files_and_colliders_change_the_key_and_expect_does_not() -> Result<(), String> {
    let s = Scratch::new("entry");
    for (rel, body) in [("store/tap.jsonl", "t"), ("store/m.map", "m"), ("store/vanilla.log", "v"), ("store/window.navmesh", "n"), ("c.bin", "c")] {
        s.w(rel, body)?;
    }
    let dir = s.0.join("store");
    let c = s.0.join("c.bin");
    let e = entry(&c, "")?;
    let key = |e: &Entry| entry_key("g", &dir, e);
    let mut seen = Seen(vec![key(&e)?]);
    seen.changed("global part", entry_key("g2", &dir, &e)?);
    seen.changed("[replay]", key(&entry(&c, "console = true\n")?)?);
    let mut noisy = e.clone();
    noisy.expect.max_payload_diffs = Some(9);
    noisy.expect.noise_payload = 2;
    assert_eq!(key(&noisy)?, key(&e)?, "[expect] is judged fresh, not keyed");
    seen.0.push(key(&e)?);
    for (f, body) in [("vanilla.log", "v2"), ("window.navmesh", "n2"), ("m.map", "m2"), ("window.end.sav", "end")] {
        s.w(&format!("store/{f}"), body)?;
        seen.changed(f, key(&e)?);
    }
    s.w("store/tap.jsonl", "t2")?;
    assert_eq!(seen.last(), key(&e)?, "a pinned file is verified, not re-hashed");
    s.rewrite_keeping_mtime("c.bin", "C")?;
    seen.changed("colliders rewritten with its size and mtime", key(&e)?);
    Ok(())
}

#[test]
fn an_entry_with_recorded_noise_is_never_served_from_the_cache() -> Result<(), String> {
    let mut e = entry(Path::new("c.bin"), "")?;
    assert!(serves(&e));
    e.expect.noise_state = 1;
    assert!(!serves(&e));
    e.expect.noise_state = 0;
    e.expect.noise_payload = 1;
    assert!(!serves(&e));
    Ok(())
}

#[test]
fn trial_switches_change_the_key_and_neutral_vars_do_not() {
    let base = part(&[("HOME", "/x")]);
    assert_eq!(base, part(&[("RSF_REGRESS_KEEP", "9"), ("RSF_COVERAGE", "/c"), ("RSF_REGRESS_LEASE", "123"), ("RSF_GATE_HELD", "1"), ("RSF_HELD_LOCKS", "gate"), ("RSF_LTO", "thin"), ("RSF_REGRESS_TIMEOUTS", "/t")]));
    let trial = part(&[("RSF_LIVE_CRITTERS", "1")]);
    assert_ne!(base, trial);
    assert!(trial.ends_with("RSF_LIVE_CRITTERS=\"1\"\n"), "{trial}");
    assert_eq!(part(&[("RSF_B", "1"), ("RSF_A", "1")]), part(&[("RSF_A", "1"), ("RSF_B", "1")]), "sorted");
}
