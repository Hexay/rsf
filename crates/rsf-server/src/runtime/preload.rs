//! What `load_world` reads that logs nothing (the truth dump, the `.map` twice over,
//! spawns.json), read on threads so the log keeps its order: started by `load_world` itself, or
//! earlier by [`preload`] for the next `load_world` of the same files (tools/replay starts it
//! before building the pins).

use std::path::PathBuf;
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

use crate::truth::spawns::SpawnPopulations;
use crate::{Error, ServerConfig, truth, world};

#[derive(PartialEq)]
struct Key {
    truth: PathBuf,
    map: PathBuf,
    seed: Option<u32>,
}

impl Key {
    fn of(cfg: &ServerConfig) -> Self {
        Self { truth: cfg.truth.clone(), map: cfg.map.clone(), seed: cfg.seed }
    }
}

pub(super) struct Started {
    key: Key,
    pub map: JoinHandle<Result<world::WorldInfo, Error>>,
    pub truth: JoinHandle<Result<truth::Truth, Error>>,
    pub parsed: JoinHandle<Result<rsf_map::Map, Error>>,
    pub spawns: JoinHandle<Result<SpawnPopulations, Error>>,
}

static PRELOADED: Mutex<Option<Started>> = Mutex::new(None);

/// Starts reading `cfg`'s files for the next [`super::load_world`] of the same truth, map and seed.
pub fn preload(cfg: &ServerConfig) {
    *PRELOADED.lock().unwrap_or_else(|e| e.into_inner()) = Some(start(cfg));
}

/// Starts reading what a running server reads on first use, in whatever frame that falls: the bones and the ocean's waves.
pub fn read_ahead(cfg: &ServerConfig) {
    truth::bones::read_ahead(&cfg.truth);
    world::ocean_waves::read_ahead(&cfg.truth);
}

/// The preloaded reads when they are `cfg`'s, else fresh ones.
pub(super) fn take_or_start(cfg: &ServerConfig) -> Started {
    match PRELOADED.lock().unwrap_or_else(|e| e.into_inner()).take() {
        Some(s) if s.key == Key::of(cfg) => s,
        _ => start(cfg),
    }
}

fn start(cfg: &ServerConfig) -> Started {
    let key = Key::of(cfg);
    let (map_path, seed, dir) = (key.map.clone(), key.seed, key.truth.clone());
    let map = thread::spawn(move || world::map::load(&map_path, seed));
    let map_path = key.map.clone();
    let parsed = thread::spawn(move || crate::physics::parse_map(&map_path));
    let truth = thread::spawn(move || truth::load(&dir));
    let path = key.truth.join("spawns.json");
    let spawns = thread::spawn(move || -> Result<_, Error> {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut defs = SpawnPopulations::from_json(&text)?;
        let checks = path.with_file_name("spawnchecks.json");
        match std::fs::read_to_string(&checks) {
            Ok(text) => defs.checks = std::sync::Arc::new(truth::spawn_checks::SpawnChecks::from_json(&text)?),
            Err(e) => tracing::warn!("{}: {e} (spawns unvalidated)", checks.display()),
        }
        Ok(defs)
    });
    Started { key, map, truth, parsed, spawns }
}

/// A thread's result; its panic goes on here.
pub(crate) fn joined<T>(r: thread::Result<T>) -> T {
    r.unwrap_or_else(|e| std::panic::resume_unwind(e))
}
