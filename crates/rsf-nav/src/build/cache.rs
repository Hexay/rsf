//! Built tiles on disk, shared by every process that called [`enable`] (tools/replay only; a server never does):
//! docs/net/replay/REGRESS.md § Tile cache. [`native::run`]'s only state between calls is the legacy flag it sets first.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, SystemTime};

use super::native::Job;
use super::tile::Fail;

/// Bump when [`key`]'s layout or the file format changes.
const VERSION: &[u8] = b"rsf-navtile-1";
const MAX_BYTES: u64 = 2 << 30;
/// A temp file this old belongs to a killed process.
const STALE: Duration = Duration::from_secs(3600);
const TMP: &str = "tmp";
const SUM: usize = blake3::OUT_LEN;

static DIR: OnceLock<PathBuf> = OnceLock::new();
static HITS: AtomicU64 = AtomicU64::new(0);
static BUILT: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);

/// Turns the cache on for this process, before its first [`crate::NavMesh`]; drops the oldest tiles over the size bound.
pub fn enable(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    prune(dir, MAX_BYTES);
    _ = DIR.set(dir.to_path_buf());
    Ok(())
}

/// Tiles read, built, and failed (never stored) since [`enable`].
pub fn counts() -> [u64; 3] {
    [&HITS, &BUILT, &FAILED].map(|c| c.load(Relaxed))
}

/// What a tile depends on beside its [`Job`]: the library, and libm and the CPU features its `cosf` picks by.
pub fn host_sum(lib: &Path) -> Option<[u8; SUM]> {
    DIR.get()?;
    let mut h = blake3::Hasher::new();
    h.update(&std::fs::read(lib).ok()?);
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    let libm = maps.lines().filter_map(|l| l.find('/').map(|i| &l[i..])).find(|p| p.contains("/libm.so") || p.contains("/libm-"))?;
    h.update(&std::fs::read(libm).ok()?);
    let cpu = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    h.update(cpu.lines().find(|l| l.starts_with("flags"))?.as_bytes());
    Some(*h.finalize().as_bytes())
}

/// The bytes of a slice of padding-free `repr(C)` values.
///
/// # Safety
/// `T` has no padding.
unsafe fn raw<T>(v: &[T]) -> &[u8] {
    // SAFETY: the slice's own memory, all initialised (no padding).
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), std::mem::size_of_val(v)) }
}

pub fn key(host: &[u8; SUM], j: &Job<'_>) -> blake3::Hash {
    let mut h = blake3::Hasher::new();
    let mut part = |b: &[u8]| {
        h.update(&(b.len() as u64).to_le_bytes());
        h.update(b);
    };
    part(VERSION);
    part(host);
    // SAFETY: f32, i32 and u8 fields only, sized without padding (`sizes` below).
    unsafe {
        part(raw(std::slice::from_ref(j.params)));
        part(raw(&j.tile));
        part(raw(&[j.min, j.max]));
        part(raw(j.verts));
        part(raw(j.tris));
        part(raw(j.volumes));
    }
    part(&[u8::from(j.areas.is_some())]);
    part(j.areas.unwrap_or_default());
    part(&[u8::from(j.knobs.legacy)]);
    part(&j.knobs.detail_dist.to_le_bytes());
    part(&j.knobs.detail_error.to_le_bytes());
    h.finalize()
}

const _: () = {
    assert!(size_of::<super::params::BuildParams>() == 10 * 4 + 4);
    assert!(size_of::<super::params::BuildVolume>() == 28 * 4);
    assert!(size_of::<crate::ffi::V3>() == 3 * 4);
};

/// The stored tile; a missing, short or corrupt file is `None`.
pub fn read(dir: &Path, key: &blake3::Hash) -> Option<Vec<u8>> {
    let mut b = std::fs::read(dir.join(key.to_hex().as_str())).ok()?;
    let sum: [u8; SUM] = b.get(..SUM)?.try_into().ok()?;
    let data = b.split_off(SUM);
    (blake3::hash(&data) == blake3::Hash::from(sum)).then_some(data)
}

/// Stores `data` by rename; a failure only costs a later build.
pub fn write(dir: &Path, key: &blake3::Hash, data: &[u8]) {
    static N: AtomicU64 = AtomicU64::new(0);
    let tmp = dir.join(format!("{}-{}.{TMP}", std::process::id(), N.fetch_add(1, Relaxed)));
    let bytes = [blake3::hash(data).as_bytes().as_slice(), data].concat();
    if std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, dir.join(key.to_hex().as_str()))).is_err() {
        _ = std::fs::remove_file(&tmp);
    }
}

/// `build`'s tile, from the cache when it is on and holds it.
pub fn through(host: Option<&[u8; SUM]>, j: &Job<'_>, build: impl FnOnce() -> Result<Vec<u8>, Fail>) -> Result<Vec<u8>, Fail> {
    let (Some(dir), Some(host)) = (DIR.get(), host) else { return build() };
    let key = key(host, j);
    if let Some(data) = read(dir, &key) {
        HITS.fetch_add(1, Relaxed);
        return Ok(data);
    }
    let r = build();
    match &r {
        Ok(data) => {
            BUILT.fetch_add(1, Relaxed);
            write(dir, &key, data);
        }
        // not stored: a failed allocation reports the same codes
        Err(_) => _ = FAILED.fetch_add(1, Relaxed),
    }
    r
}

/// Removes dead temp files, then the oldest tiles until at most three quarters of `max` are left once it is passed.
pub fn prune(dir: &Path, max: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut all: Vec<(SystemTime, u64, PathBuf)> =
        rd.filter_map(|d| { let d = d.ok()?; let m = d.metadata().ok()?; Some((m.modified().ok()?, m.len(), d.path())) }).collect();
    let dead = |t: &SystemTime, p: &Path| p.extension().is_some_and(|x| x == TMP) && t.elapsed().is_ok_and(|e| e > STALE);
    all.retain(|(t, _, p)| !(dead(t, p) && std::fs::remove_file(p).is_ok()));
    let mut total: u64 = all.iter().map(|f| f.1).sum();
    if total <= max {
        return;
    }
    all.sort();
    for (_, len, p) in all {
        if total <= max / 4 * 3 {
            break;
        }
        _ = std::fs::remove_file(p);
        total -= len;
    }
}
