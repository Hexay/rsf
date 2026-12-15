//! One regression entry: `data/regress/<name>.toml` → its pinned files in `out/regress/<name>/`.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Entries, one `<name>.toml` each.
pub const ENTRIES: &str = "data/regress";
/// The on-demand set (frame-recorded twins kept out of waves): `RSF_REGRESS_SET=data/regress-framed`.
pub const FRAMED: &str = "data/regress-framed";

/// The entry set this run reads: `RSF_REGRESS_SET` (e.g. [`FRAMED`]), else [`ENTRIES`].
pub fn entries_dir() -> PathBuf {
    std::env::var_os("RSF_REGRESS_SET").map_or_else(|| PathBuf::from(ENTRIES), PathBuf::from)
}

/// Both sets share the store (`out/regress/<name>/`, its inputs and cache), so a name lives in one set only.
fn check_unique(name: &str) -> Result<(), String> {
    let here = entries_dir();
    let other = if here == Path::new(FRAMED) { ENTRIES } else { FRAMED };
    let dup = Path::new(other).join(format!("{name}.toml"));
    if dup.exists() {
        return Err(format!("{name}: in both {} and {}; an entry name lives in one set", here.display(), dup.display()));
    }
    Ok(())
}
/// Pinned captures, `<name>/`, and each run's replay output (`rundir.rs`).
pub const STORE: &str = "out/regress";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub note: String,
    /// The run directory it was pinned from (gitignored, may be gone).
    pub source: String,
    /// `regress run --quick <area>`; `None` = [`default_area`] of the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    /// Moved by shared-RNG draw shifts before: every `--quick` tier runs it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rng_canary: bool,
    pub replay: Replay,
    /// File name in the store → blake3 hex.
    pub files: BTreeMap<String, String>,
    pub expect: Expect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Replay {
    pub from_mark: String,
    pub to_mark: String,
    /// The `.map`'s file name in the store (the server reads seed and size from it).
    pub map: String,
    /// `None` = rsf_server's default bake for the build.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colliders: Option<String>,
    pub moderators: Vec<u64>,
    #[serde(default)]
    pub console: bool,
    /// Ours' animal AI runs instead of the `animals` pins (`spawn::ai_args`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub live_animals: bool,
    /// Ours' frames on vanilla's recorded frame times (`+rsf.framegrid 1`; docs/net/replay/SESSIONS.md § Frame grid).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub frame_grid: bool,
    /// The entry's own server args, joined by spaces after `RSF_REGRESS_SERVER`'s (`["+rsf.wolf.live 1"]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub server: Vec<String>,
    /// A checkpoint entry (`checkpoint.rs`): the store's save it opens from (else `window.sav`),
    /// the end save (else `window.end.sav` when pinned) and its marker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_end: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_mark: Option<String>,
    /// A det entry (`crate::det`): ours in lockstep from the det run's boot save; the marks are unused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub det: Option<crate::det::Spec>,
}

/// Ceilings; `regress run --update` lowers them to the current numbers, never raises them;
/// `--accept <reason>` resets named entries to the current numbers and logs why in `accepted`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Expect {
    pub max_differ: u64,
    pub max_unmapped: u64,
    pub max_kicked: u64,
    pub max_unequal_probes: u64,
    /// World-state differences at the window's end (report `state.totals.differences`); absent =
    /// not checked (a pin without end saves).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_state_diffs: Option<u64>,
    /// Actions whose first key-matched RPC differs in bytes (report `totals.payload`, `payload.rs`);
    /// absent = not checked yet, seeded by the next `--update`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_payload_diffs: Option<u64>,
    /// Spread of payload≠ / state≠ over N runs of one binary, written only by `regress noise`
    /// (docs/net/replay/WIRE-JUDGE.md § Noise).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub noise_payload: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub noise_state: u64,
    /// A det entry's exact prefix floor (`crate::det`): fewer frames before the first divergence = regressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_det_prefix: Option<u64>,
    /// Cause keys (`outcome::cause_key`), matched as substrings: any present = regressed.
    #[serde(default)]
    pub absent: Vec<String>,
    /// The causes at the last pin/update; one gone by the next `--update` moves to `absent`.
    #[serde(default)]
    pub causes: Vec<String>,
    /// Each `--accept`: its reason and what it let through (comments don't survive a re-save).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepted: Vec<String>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// A checkpoint entry (`<entry>@<k>`) keeps its toml in its store, outside the gate set, until
/// it is copied into `data/regress/`.
pub fn toml_path(name: &str) -> PathBuf {
    let tracked = entries_dir().join(format!("{name}.toml"));
    if name.contains('@') && !tracked.exists() { store(name).join(DERIVED_TOML) } else { tracked }
}

pub const DERIVED_TOML: &str = "entry.toml";

pub fn store(name: &str) -> PathBuf {
    Path::new(STORE).join(name)
}

pub fn load(name: &str) -> Result<Entry, String> {
    check_unique(name)?;
    let p = toml_path(name);
    let s = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    toml::from_str(&s).map_err(|e| format!("{}: {e}", p.display()))
}

pub fn save(name: &str, e: &Entry) -> Result<(), String> {
    check_unique(name)?;
    let p = toml_path(name);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let s = toml::to_string_pretty(e).map_err(|e| e.to_string())?;
    std::fs::write(&p, s).map_err(|e| format!("{}: {e}", p.display()))
}

/// Every entry name, sorted.
pub fn names() -> Result<Vec<String>, String> {
    let Ok(rd) = std::fs::read_dir(entries_dir()) else { return Ok(Vec::new()) };
    let mut out: Vec<String> = rd
        .filter_map(Result::ok)
        .filter_map(|d| d.file_name().to_str()?.strip_suffix(".toml").map(str::to_owned))
        .collect();
    out.sort();
    Ok(out)
}

/// The name up to its first `-`, digits trimmed: `combat2-eats-s18` → `combat`.
pub fn default_area(name: &str) -> &str {
    name.split('-').next().unwrap_or(name).trim_end_matches(|c: char| c.is_ascii_digit())
}

/// `--quick <area>`: the entries of `area`, plus every `rng_canary` one.
pub fn quick(area: &str, all: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for n in all {
        let e = load(n)?;
        if e.rng_canary || e.area.as_deref().unwrap_or_else(|| default_area(n)) == area {
            out.push(n.clone());
        }
    }
    Ok(out)
}

pub fn checksum(p: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("{}: {e}", p.display()))?;
        if n == 0 {
            return Ok(h.finalize().to_hex().to_string());
        }
        h.update(&buf[..n]);
    }
}

/// `regress verify <entry>…`: each store against its toml's checksums, no replay (tools/regress-install.sh).
pub fn verify_cli(names: &[String]) -> Result<u8, String> {
    let mut bad = 0;
    for name in names {
        match load(name).and_then(|e| verify(name, &e)) {
            Ok(()) => println!("OK      {name}"),
            Err(err) => {
                println!("BAD     {name} {err}");
                bad += 1;
            }
        }
    }
    Ok(u8::from(bad > 0))
}

/// `Err` names the first pinned file that is missing or no longer matches its checksum.
pub fn verify(name: &str, e: &Entry) -> Result<(), String> {
    let dir = store(name);
    for (f, sum) in &e.files {
        let p = dir.join(f);
        if !p.exists() {
            return Err(format!("MISSING {}", p.display()));
        }
        if &checksum(&p)? != sum {
            return Err(format!("CHANGED {}", p.display()));
        }
    }
    Ok(())
}

/// `live_animals` wants a capture with HerdTap's `gen2_state` records in `rand.jsonl`
/// (docs/net/replay/REGRESS.md § Regression set); `Err` = it lacks them.
pub fn check_live(name: &str, e: &Entry) -> Result<(), String> {
    use std::io::BufRead;
    if !e.replay.live_animals {
        return Ok(());
    }
    let p = store(name).join("rand.jsonl");
    let f = std::fs::File::open(&p).map_err(|err| format!("{}: {err}", p.display()))?;
    for l in std::io::BufReader::new(f).lines() {
        if l.map_err(|err| format!("{}: {err}", p.display()))?.contains("\"clock\":\"gen2_state\"") {
            return Ok(());
        }
    }
    Err("live_animals on a capture without gen2_state records".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_area_drops_the_wave_digit() {
        assert_eq!(super::default_area("combat2-eats-s18"), "combat");
        assert_eq!(super::default_area("world-paint"), "world");
        assert_eq!(super::default_area("solo"), "solo");
    }

    // the cache key hashes the serialized `[replay]`: an entry without `server` keeps its key
    #[test]
    fn server_args_parse_and_an_absent_list_serializes_as_before() -> Result<(), String> {
        let base = "from_mark = \"a\"\nto_mark = \"b\"\nmap = \"m\"\nmoderators = []\n";
        let r: super::Replay = toml::from_str(base).map_err(|e| e.to_string())?;
        assert!(r.server.is_empty());
        assert!(!toml::to_string(&r).map_err(|e| e.to_string())?.contains("server"));
        let r: super::Replay = toml::from_str(&format!("{base}server = [\"+rsf.wolf.live 1\"]\n")).map_err(|e| e.to_string())?;
        assert_eq!(r.server, ["+rsf.wolf.live 1"]);
        Ok(())
    }
}
