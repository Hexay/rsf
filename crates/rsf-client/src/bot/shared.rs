//! What the bots of one process share: the run config, the build's data, the intent log, the
//! session's own coverage, and a blackboard for the multi-bot templates.

use std::cell::RefCell;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use rsf_net::Vector3;

use super::log::SharedLog;
use super::surface::{Coverage, Surface};
use super::truth::Truth;

#[derive(Debug, Clone)]
pub struct BotConfig {
    pub server: SocketAddr,
    pub bots: usize,
    pub scenario: String,
    pub seed: u64,
    pub surface: Option<PathBuf>,
    pub coverage: Option<PathBuf>,
    /// `dev` (rsf-server), `loopback` (vanilla + RsfTap loopback auth), `steam` (one bot).
    pub auth: String,
    pub duration: Duration,
    pub out: Option<PathBuf>,
    pub truth: PathBuf,
    /// A `.map` for terrain heights (walking and placement stay on the ground).
    pub map: Option<PathBuf>,
    /// Share of picks made uniformly instead of by coverage.
    pub explore: f32,
    /// Where the bots gather (teleported there at setup); bot 0's spawn when unset. Pick open
    /// ground: monument and road meshes are not entities, so the walk cannot steer around them.
    pub rally: Option<(f32, f32)>,
}

/// A code-locked box another bot may try.
#[derive(Debug, Clone)]
pub struct LockedBox {
    pub owner: usize,
    pub box_id: u64,
    pub lock_id: u64,
    pub code: String,
    pub pos: Vector3,
}

#[derive(Debug, Clone)]
pub struct Sleeper {
    pub bot: usize,
    pub userid: u64,
    pub pos: Vector3,
}

#[derive(Debug, Default)]
pub struct Board {
    /// The common area every bot gathers around (bot 0's spawn).
    pub rally: Option<Vector3>,
    pub locks: Vec<LockedBox>,
    pub sleepers: Vec<Sleeper>,
    /// Bots asked to stand still (a duel's victim) until the instant passes.
    pub hold: HashMap<usize, std::time::Instant>,
    /// userid per bot index, once joined.
    pub userids: HashMap<usize, u64>,
}

pub struct Shared {
    pub cfg: BotConfig,
    pub surface: Surface,
    pub truth: Truth,
    pub coverage: Coverage,
    /// Intents this process already sent, by surface key: steers away from repeats.
    pub local: RefCell<HashMap<String, u64>>,
    pub log: SharedLog,
    pub ground: Option<super::ground::Ground>,
    pub board: RefCell<Board>,
}

impl Shared {
    /// Terrain height at (x, z), if a map was given.
    pub fn ground(&self, x: f32, z: f32) -> Option<f32> {
        self.ground.as_ref().map(|g| g.height(x, z))
    }

    /// Moves the rally ~200 m away (towards `angle`, radians) to standable ground: the server said
    /// nothing can be built here (a monument's no-build zone, which the `.map` does not mark).
    /// Every bot finds itself far from the new rally and teleports there.
    pub fn relocate_rally(&self, angle: f32) {
        let Some(old) = self.board.borrow().rally.clone() else { return };
        let (x, z) = (old.x + 200.0 * angle.cos(), old.z + 200.0 * angle.sin());
        let (x, z) = self.ground.as_ref().and_then(|g| g.rally_near(x, z)).unwrap_or((x, z));
        let y = self.ground(x, z).unwrap_or(old.y);
        tracing::info!(from = ?(old.x, old.z), to = ?(x, z), "no building here: rally moved");
        self.board.borrow_mut().rally = Some(Vector3 { x, y, z });
    }

    pub fn times_exercised(&self, key: &str) -> u64 {
        self.coverage.count(key) + self.local.borrow().get(key).copied().unwrap_or(0)
    }

    pub fn exercised(&self, key: &str) {
        *self.local.borrow_mut().entry(key.to_owned()).or_default() += 1;
    }
}
