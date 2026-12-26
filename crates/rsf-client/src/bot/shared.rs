//! What the bots of one process share: the run config, the build's data, the intent log, the
//! session's own coverage, the join pacing, and one blackboard per bot group for the multi-bot
//! templates (groups never interact).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rsf_net::Vector3;

use super::log::SharedLog;
use super::surface::{Coverage, Surface};
use super::truth::Truth;

/// Vanilla's RakNet answers ID_IP_RECENTLY_CONNECTED to a quicker second connect from 127.0.0.1.
const JOIN_GAP: Duration = Duration::from_millis(2500);

#[derive(Debug, Clone)]
pub struct BotConfig {
    pub server: SocketAddr,
    /// Bots per group.
    pub bots: usize,
    /// Isolated groups, each at its own rally (bot `i` is in group `i % groups`).
    pub groups: usize,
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
    /// Group 0's rally (teleported there at setup). Pick open ground: monument and road meshes
    /// are not entities, so the walk cannot steer around them.
    pub rally: Option<(f32, f32)>,
    /// `rsf-client rallies` output: build-OK spots the groups are spread over.
    pub rallies: Option<PathBuf>,
    /// Fixed steps instead of the scenario loop (`script.rs`).
    pub script: Option<PathBuf>,
    /// ClientReady's info carries `global.god` (a script's `god` line): `BasePlayer.IsGod`.
    pub god: bool,
    /// Added to every bot's index for its SteamID and name, so two bot processes can share a server.
    pub id_base: u64,
}

impl BotConfig {
    pub fn total(&self) -> usize {
        self.bots * self.groups.max(1)
    }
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
    /// The common area the group's bots gather around.
    pub rally: Option<Vector3>,
    pub locks: Vec<LockedBox>,
    pub sleepers: Vec<Sleeper>,
    /// Bots asked to stand still (a duel's victim) until the instant passes.
    pub hold: HashMap<usize, Instant>,
    /// userid per bot index, once joined.
    pub userids: HashMap<usize, u64>,
    /// No placement templates until then: the rally had nowhere better to go after a no-build toast.
    pub no_place_until: Option<Instant>,
    /// Net ids that vanished from close by (destroyed): the `mutate` scenario's dead targets.
    pub gone: Vec<u64>,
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
    /// One per group.
    pub boards: Vec<RefCell<Board>>,
    /// Precomputed rally spots (`--rallies`).
    pub spots: Vec<(f32, f32)>,
    /// The build's setup routes to each RPC class with surface entries (`gaps.rs`).
    pub gaps: super::gaps::Gaps,
    /// The earliest instant the next connect may start.
    pub next_join: Cell<Instant>,
    /// Bots whose join has finished, joined or failed (the script's `joined` step).
    pub joins_done: Cell<usize>,
    /// Arrivals at the script's `meet` barriers, all bots and barriers together.
    pub met: Cell<usize>,
}

impl Shared {
    /// Terrain height at (x, z), if a map was given.
    pub fn ground(&self, x: f32, z: f32) -> Option<f32> {
        self.ground.as_ref().map(|g| g.height(x, z))
    }

    pub fn group(&self, idx: usize) -> usize {
        idx % self.cfg.groups.max(1)
    }

    /// The bot's place within its group (0 = the group's first to join).
    pub fn member(&self, idx: usize) -> usize {
        idx / self.cfg.groups.max(1)
    }

    pub fn board_of(&self, idx: usize) -> &RefCell<Board> {
        &self.boards[self.group(idx)]
    }

    pub fn rally_at(&self, x: f32, z: f32, fallback_y: f32) -> Vector3 {
        Vector3 { x, y: self.ground(x, z).unwrap_or(fallback_y), z }
    }

    /// Gives every group its precomputed spot (`--rallies`), `--rally` for group 0.
    pub fn assign_rallies(&self) {
        let spots = super::rally::assign(&self.spots, self.boards.len());
        let closest = super::rally::closest_pair(&spots);
        if spots.len() < self.boards.len() || closest < super::rally::GROUP_SEPARATION {
            tracing::warn!(groups = self.boards.len(), spots = spots.len(), closest, "not every group has its own spot far enough from the others");
        }
        for (g, b) in self.boards.iter().enumerate() {
            let at = if g == 0 { self.cfg.rally.or(spots.first().copied()) } else { spots.get(g).copied() };
            if let Some((x, z)) = at {
                b.borrow_mut().rally = Some(self.rally_at(x, z, 0.0));
            }
        }
    }

    /// Waits for this connect's slot: joins from one process start [`JOIN_GAP`] apart.
    pub async fn join_slot(&self) {
        let at = self.next_join.get().max(Instant::now());
        self.next_join.set(at + JOIN_GAP);
        tokio::time::sleep_until(at.into()).await;
    }

    /// The server said nothing can be built at the rally of `idx`'s group (a monument's no-build
    /// zone): with `--rallies` (buildable spots first, but a small map may have none) placements
    /// pause and boxes are spawned instead (`Bot::place_box`); without, the rally moves ~200 m
    /// (towards `angle`, radians) to standable ground, and every bot of the group teleports there.
    pub fn relocate_rally(&self, idx: usize, angle: f32) {
        let g = self.group(idx);
        let Some(old) = self.boards[g].borrow().rally.clone() else { return };
        if !self.spots.is_empty() {
            self.boards[g].borrow_mut().no_place_until = Some(Instant::now() + Duration::from_secs(120));
            return;
        }
        let (x, z) = (old.x + 200.0 * angle.cos(), old.z + 200.0 * angle.sin());
        let (x, z) = self.ground.as_ref().and_then(|g| g.rally_near(x, z)).unwrap_or((x, z));
        tracing::info!(group = g, from = ?(old.x, old.z), to = ?(x, z), "no building here: rally moved");
        self.boards[g].borrow_mut().rally = Some(self.rally_at(x, z, old.y));
    }

    pub fn times_exercised(&self, key: &str) -> u64 {
        self.coverage.count(key) + self.local.borrow().get(key).copied().unwrap_or(0)
    }

    pub fn exercised(&self, key: &str) {
        *self.local.borrow_mut().entry(key.to_owned()).or_default() += 1;
    }
}
