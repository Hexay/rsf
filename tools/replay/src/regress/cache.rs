//! Per-entry outcome cache, `out/regress/<name>/cache/<key>.json` (docs/net/replay/REGRESS.md § Outcome cache).
//!
//! A `--fast` window replay is deterministic in its inputs, so the key hashes all of them: this
//! binary's bytes (the child and the judge), the entry's `[replay]` section and pinned file checksums, the store files
//! the child reads that `[files]` doesn't pin (by content), the bakes it reads (`BAKES`, but agents' [`scratch`] in them) and the files named by
//! `PATH_ENV` and [`spawn::rustnative`] (by [`stamp`]), every `data/` file outside `data/regress/`,
//! `sendcount::KNOWN` and `UNREAD` (allow-lists, probes, schema: by content) and the env overrides in `ENV`.
//! Ceilings are judged fresh on every run; only the replay is skipped. An entry with recorded noise is never
//! served ([`serves`]).

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::entry::{self, Entry};
use super::outcome::Outcome;
use super::spawn;

const BAKES: [&str; 8] = ["out/truth", "out/physics", "out/building", "out/combat", "out/climate", "out/occlusion", "out/ledger", "out/nav"];
const ENV: [&str; 10] = ["RSF_TRUTH", "RSF_REGRESS_TRUTH", "RSF_MAP", "RSF_COLLIDERS", "RSF_REGRESS_COLLIDERS", "STATEDIFF_EXAMPLES", "RSF_REGRESS_LIVE_ANIMALS", "RSF_RUSTNATIVE", "RSF_REGRESS_FRAME_GRID", "RSF_WATCH"];
/// `ENV` vars that name a file or dir: what's there is keyed too (a staged dump rewritten under one path).
const PATH_ENV: [&str; 5] = ["RSF_TRUTH", "RSF_REGRESS_TRUTH", "RSF_MAP", "RSF_COLLIDERS", "RSF_REGRESS_COLLIDERS"];
/// `RSF_*` vars left out of the key: prune count; set per child by `run.rs`; the prune lease (a pid); the gate hold;
/// tools/locked.sh's held locks (a wave's `ab-bytes.sh --seed` runs outside any hold, its A/Bs inside one: every seed missed);
/// `RSF_LTO`, read only by rsf-server's build.rs (a wave builds and replays with it set, agents without);
/// per-entry time limits (tools/ab-bytes.sh sets them, a wave's seed doesn't); the tile cache's place (its tiles are what
/// a build gives).
const NEUTRAL: [&str; 8] =
    ["RSF_REGRESS_KEEP", "RSF_COVERAGE", super::lease::ENV, super::slot::GATE_ENV, "RSF_HELD_LOCKS", "RSF_LTO", super::run::TIMEOUTS_ENV, spawn::NAVTILES_ENV];
/// data/ paths no replay opens, left out of the key (its header has the proof).
const UNREAD: &str = "data/replay-unread.txt";
/// Cached outcomes (about 2 kB each) kept per entry, newest first. Gotcha: agents replaying one entry again and again
/// must not push out a full proof's outcome before the gate reads it (tools/proof-accept.sh).
const KEEP: usize = 64;

/// Whether `e`'s cached outcome may stand in for a replay: not with recorded noise, where one cached sample would
/// stand for every later run (docs/net/replay/WIRE-JUDGE.md § Noise).
pub fn serves(e: &Entry) -> bool {
    e.expect.noise_payload == 0 && e.expect.noise_state == 0
}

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

/// A dir right under the bake root `bake` not named for a build (`out/physics/buoy/`): an agent's scratch, which no
/// replay reads. Keyed, any write there moved every entry's key: proofs then missed the whole cache at the gate.
fn scratch(bake: &Path, p: &Path) -> bool {
    p.parent() == Some(bake) && p.is_dir() && !p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()))
}

/// Path, size, mtime, ctime and inode of the file `p` or every file under the dir `p` but `skip` (none if absent):
/// content hashing ~1.4 GB of bakes per run is too slow, and a rewrite that keeps size and mtime (`cp -p`) still moves
/// ctime.
fn stamp(p: &Path, skip: &dyn Fn(&Path) -> bool, h: &mut blake3::Hasher) -> Result<(), String> {
    let mut fs = Vec::new();
    if p.is_dir() {
        files(p, &|f| volatile(f) || skip(f), &mut fs);
    } else if p.exists() {
        fs.push(p.to_path_buf());
    }
    for f in fs {
        let m = std::fs::metadata(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        h.update(format!("{} {} {:?} {}.{} {}\n", f.display(), m.len(), m.modified().ok(), m.ctime(), m.ctime_nsec(), m.ino()).as_bytes());
    }
    Ok(())
}

/// The part of every key shared by all entries of this process.
fn global() -> Result<&'static str, String> {
    static G: OnceLock<Result<String, String>> = OnceLock::new();
    G.get_or_init(|| {
        let mut named: Vec<PathBuf> = PATH_ENV.iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
        named.push(spawn::rustnative().into());
        // the image each entry's replay child runs (run::replay_in)
        inputs(Path::new(""), &super::child::self_exe()?, &named, &env_part(std::env::vars_os()))
    })
    .as_deref()
    .map_err(Clone::clone)
}

/// [`global`]'s hash over the checkout at `root` ("" = cwd, as run): the binary, bakes, the `named` paths, `data/` and env.
fn inputs(root: &Path, exe: &Path, named: &[PathBuf], env: &str) -> Result<String, String> {
    let mut h = blake3::Hasher::new();
    h.update(entry::checksum(exe)?.as_bytes());
    for dir in BAKES {
        let bake = root.join(dir);
        stamp(&bake, &|p| scratch(&bake, p), &mut h)?;
    }
    for p in named {
        stamp(&root.join(p), &|_| false, &mut h)?;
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

/// The cache key of entry `name`'s replay with this binary.
pub fn key(name: &str, e: &Entry) -> Result<String, String> {
    entry_key(global()?, &entry::store(name), e)
}

/// [`key`] with the shared part `global` and the store `dir`.
fn entry_key(global: &str, dir: &Path, e: &Entry) -> Result<String, String> {
    let mut h = blake3::Hasher::new();
    h.update(global.as_bytes());
    h.update(toml::to_string(&e.replay).map_err(|err| err.to_string())?.as_bytes());
    if e.replay.det.is_some() {
        h.update(entry::checksum(&crate::det::physx_exe()?)?.as_bytes());
    }
    for (f, sum) in &e.files {
        h.update(format!("{f} {sum}\n").as_bytes());
    }
    // spawn::command's and kicks.rs's reads; `[files]` pins some of them, verified before every run
    let end = e.replay.save_end.as_deref().unwrap_or(crate::statediff::VANILLA_END);
    let save = e.replay.save.as_deref().unwrap_or("window.sav");
    for f in ["tap.jsonl", save, &e.replay.map, end, spawn::WINDOW_NAVMESH, super::kicks::VANILLA_LOG] {
        let p = dir.join(f);
        if !e.files.contains_key(f) && p.is_file() {
            h.update(format!("{f} {}\n", entry::checksum(&p)?).as_bytes());
        }
    }
    if let Some(c) = e.replay.colliders.as_deref() {
        stamp(Path::new(c), &|_| false, &mut h)?;
    }
    Ok(h.finalize().to_hex()[..32].to_owned())
}

/// The file in each run dir naming the binaries that made it ([`binary_id`]).
pub const BINARY: &str = "binary";

/// The images an entry's replay runs, by content: this binary (child and judge) and, for a det entry, its `-physx`
/// child. Equal ids, equal judge and server; a summary over run dirs holds them to one ([`super::det`]).
pub fn binary_id(e: &Entry) -> Result<String, String> {
    static EXE: OnceLock<Result<String, String>> = OnceLock::new();
    let exe = EXE.get_or_init(|| entry::checksum(&super::child::self_exe()?)).clone()?;
    match e.replay.det {
        Some(_) => Ok(format!("{exe} {}", entry::checksum(&crate::det::physx_exe()?)?)),
        None => Ok(format!("{exe} -")),
    }
}

/// `replay regress key <name>…`: `<name> <key>` per entry whose captures verify (tools/ab-bytes.sh keys its
/// output-digest cache on it); an entry that doesn't load or verify prints nothing.
pub fn print_keys(names: &[String]) -> Result<u8, String> {
    for n in names {
        if let Some(k) = entry::load(n).ok().filter(|e| entry::verify(n, e).is_ok()).and_then(|e| key(n, &e).ok()) {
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
#[path = "cache_tests.rs"]
mod tests;
