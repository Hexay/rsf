//! Per-entry outcome cache, `out/regress/<name>/cache/<key>.json` (docs/net/replay/REGRESS.md § Outcome cache).
//!
//! A `--fast` window replay is deterministic in its inputs, so the key hashes all of them: this
//! binary's bytes, the entry's `[replay]` section and pinned file checksums, the bakes it reads
//! (`BAKES`, by path + size + mtime like fixgate's stamp), every `data/` file outside
//! `data/regress/`, `sendcount::KNOWN` and `UNREAD` (allow-lists, probes, schema: by content) and the env overrides in `ENV`.
//! Ceilings are judged fresh on every run; only the replay is skipped.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::entry::{self, Entry};
use super::outcome::Outcome;

const BAKES: [&str; 8] = ["out/truth", "out/physics", "out/building", "out/combat", "out/climate", "out/occlusion", "out/ledger", "out/nav"];
const ENV: [&str; 10] = ["RSF_TRUTH", "RSF_REGRESS_TRUTH", "RSF_MAP", "RSF_COLLIDERS", "RSF_REGRESS_COLLIDERS", "STATEDIFF_EXAMPLES", "RSF_REGRESS_LIVE_ANIMALS", "RSF_RUSTNATIVE", "RSF_REGRESS_FRAME_GRID", "RSF_WATCH"];
/// `RSF_*` vars left out of the key: prune count; set per child by `run.rs`; the prune lease (a pid); the gate hold;
/// tools/locked.sh's held locks (a wave's `ab-bytes.sh --seed` runs outside any hold, its A/Bs inside one: every seed missed);
/// `RSF_LTO`, read only by rsf-server's build.rs (a wave builds and replays with it set, agents without);
/// per-entry time limits (tools/ab-bytes.sh sets them, a wave's seed doesn't).
const NEUTRAL: [&str; 7] = ["RSF_REGRESS_KEEP", "RSF_COVERAGE", super::lease::ENV, super::slot::GATE_ENV, "RSF_HELD_LOCKS", "RSF_LTO", super::run::TIMEOUTS_ENV];
/// data/ paths no replay opens, left out of the key (its header has the proof).
const UNREAD: &str = "data/replay-unread.txt";
/// Cached outcomes kept per entry (newest first): one per recent binary.
const KEEP: usize = 6;

/// Files under `root` (recursive), sorted, skipping `skip`.
fn files(root: &Path, skip: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    for d in rd.filter_map(Result::ok) {
        let p = d.path();
        if skip(&p) {
            continue;
        }
        if p.is_dir() {
            files(&p, skip, out);
        } else {
            out.push(p);
        }
    }
    out.sort();
}

fn volatile(p: &Path) -> bool {
    let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
    n.ends_with("-shm") || n.ends_with(".lock")
}

/// The part of every key shared by all entries of this process.
fn global() -> Result<&'static str, String> {
    static G: OnceLock<Result<String, String>> = OnceLock::new();
    // the image each entry's replay child runs (run::replay_in)
    G.get_or_init(|| inputs(Path::new(""), &super::child::self_exe()?, &env_part(std::env::vars_os())))
        .as_deref()
        .map_err(Clone::clone)
}

/// [`global`]'s hash over the checkout at `root` ("" = cwd, as run): the binary, bakes, `data/` and env.
fn inputs(root: &Path, exe: &Path, env: &str) -> Result<String, String> {
    let mut h = blake3::Hasher::new();
    h.update(entry::checksum(exe)?.as_bytes());
    let mut bakes = Vec::new();
    for dir in BAKES {
        files(&root.join(dir), &volatile, &mut bakes);
    }
    for p in bakes {
        let m = std::fs::metadata(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        h.update(format!("{} {} {:?}\n", p.display(), m.len(), m.modified().ok()).as_bytes());
    }
    let mut data = Vec::new();
    let entries = root.join(super::entry::ENTRIES);
    let framed = root.join(super::entry::FRAMED);
    // a ceiling, judged fresh like each entry's [expect], not a replay input
    let known = root.join(super::sendcount::KNOWN);
    let unread = unread(root)?;
    let skip = |p: &Path| p.starts_with(&entries) || p.starts_with(&framed) || p == known || unread.iter().any(|u| p.starts_with(u));
    files(&root.join("data"), &skip, &mut data);
    for p in data {
        h.update(format!("{}\n{}\n", p.display(), entry::checksum(&p)?).as_bytes());
    }
    h.update(env.as_bytes());
    Ok(h.finalize().to_hex().to_string())
}

/// The paths listed in [`UNREAD`] (none when it's absent), under `root`.
fn unread(root: &Path) -> Result<Vec<PathBuf>, String> {
    let p = root.join(UNREAD);
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", p.display())),
    };
    Ok(text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| root.join(l)).collect())
}

/// `ENV`, then every other `RSF_*` var set (trial switches such as `RSF_LIVE_CRITTERS`), sorted;
/// `NEUTRAL` ones never change an outcome.
pub(super) fn env_part(vars: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>) -> String {
    let mut rsf: Vec<(String, std::ffi::OsString)> = vars
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v)))
        .filter(|(k, _)| k.starts_with("RSF_") && !ENV.contains(&k.as_str()) && !NEUTRAL.contains(&k.as_str()))
        .collect();
    rsf.sort();
    let mut s: String = ENV.iter().map(|k| format!("{k}={:?}\n", std::env::var_os(k))).collect();
    rsf.iter().for_each(|(k, v)| s += &format!("{k}={v:?}\n"));
    s
}

/// The cache key of `e`'s replay with this binary.
pub fn key(e: &Entry) -> Result<String, String> {
    let mut h = blake3::Hasher::new();
    h.update(global()?.as_bytes());
    h.update(toml::to_string(&e.replay).map_err(|err| err.to_string())?.as_bytes());
    if e.replay.det.is_some() {
        h.update(entry::checksum(&crate::det::physx_exe()?)?.as_bytes());
    }
    for (f, sum) in &e.files {
        h.update(format!("{f} {sum}\n").as_bytes());
    }
    if let Some(m) = e.replay.colliders.as_deref().and_then(|c| std::fs::metadata(c).ok()) {
        h.update(format!("{} {:?}\n", m.len(), m.modified().ok()).as_bytes());
    }
    Ok(h.finalize().to_hex()[..32].to_owned())
}

/// `replay regress key <name>…`: `<name> <key>` per entry whose captures verify (tools/ab-bytes.sh keys its
/// output-digest cache on it); an entry that doesn't load or verify prints nothing.
pub fn print_keys(names: &[String]) -> Result<u8, String> {
    for n in names {
        if let Some(k) = entry::load(n).ok().filter(|e| entry::verify(n, e).is_ok()).and_then(|e| key(&e).ok()) {
            println!("{n} {k}");
        }
    }
    Ok(0)
}

fn path(name: &str, key: &str) -> PathBuf {
    entry::store(name).join("cache").join(format!("{key}.json"))
}

pub fn get(name: &str, key: &str) -> Option<Outcome> {
    serde_json::from_str(&std::fs::read_to_string(path(name, key)).ok()?).ok()
}

pub fn has(name: &str, key: &str) -> bool {
    path(name, key).exists()
}

/// Stores `o` (write + rename: parallel runs of one entry don't see a partial file), then drops
/// all but the newest [`KEEP`].
pub fn put(name: &str, key: &str, o: &Outcome) {
    let p = path(name, key);
    let Some(dir) = p.parent() else { return };
    let tmp = dir.join(format!(".{key}.{}", std::process::id()));
    let ok = std::fs::create_dir_all(dir).is_ok()
        && serde_json::to_string(o).is_ok_and(|s| std::fs::write(&tmp, s).is_ok())
        && std::fs::rename(&tmp, &p).is_ok();
    if !ok {
        _ = std::fs::remove_file(&tmp);
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut all: Vec<_> = rd
        .filter_map(Result::ok)
        .filter(|d| d.path().extension().is_some_and(|x| x == "json"))
        .map(|d| (d.metadata().and_then(|m| m.modified()).ok(), d.path()))
        .collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, old) in all.into_iter().skip(KEEP) {
        _ = std::fs::remove_file(old);
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    fn part(vars: &[(&str, &str)]) -> String {
        super::env_part(vars.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))))
    }

    /// tools/ab-bytes.sh skips an A replay on a key match, so every input must move the key.
    #[test]
    fn binary_bakes_data_and_env_each_change_the_key_and_entries_do_not() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("rsf-cache-key-{}", std::process::id()));
        let w = |rel: &str, body: &str| -> Result<(), String> {
            let p = root.join(rel);
            let dir = p.parent().ok_or("no parent")?;
            std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&p, body)).map_err(|e| format!("{}: {e}", p.display()))
        };
        for (rel, body) in [("bin/replay", "exe"), ("out/truth/t.bin", "t"), ("data/pins.toml", "p"), ("data/regress/e.toml", "e")] {
            w(rel, body)?;
        }
        let exe = root.join("bin/replay");
        let key = |env: &str| super::inputs(&root, &exe, env);
        let mut seen = vec![key("")?];
        let mut changed = |what: &str, k: String| {
            assert!(!seen.contains(&k), "{what} did not change the key");
            seen.push(k);
        };
        w("bin/replay", "exe2")?;
        changed("binary", key("")?);
        w("out/truth/t.bin", "t-longer")?;
        changed("bake", key("")?);
        w("data/pins.toml", "p2")?;
        changed("data/", key("")?);
        changed("env", key("RSF_LIVE_CRITTERS=\"1\"\n")?);
        let last = key("")?;
        w("data/regress/e.toml", "e2")?;
        assert_eq!(last, key("")?, "an entry toml is keyed per entry, not globally");
        w(super::UNREAD, "# why\ndata/repro/\n")?;
        let last = key("")?;
        w("data/repro/x.txt", "r")?;
        assert_eq!(last, key("")?, "an UNREAD path is not keyed");
        w("data/reprox.txt", "r")?;
        changed("a path merely prefixed by an UNREAD one", key("")?);
        _ = std::fs::remove_dir_all(&root);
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
}
