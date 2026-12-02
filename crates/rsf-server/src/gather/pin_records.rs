//! The per-record types of `rsf.pins` (see `pins`).

use serde::Deserialize;

use crate::math::Vec3;

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Pin {
    /// The ore node or tree the spot belongs to.
    pub node: u64,
    pub pos: [f32; 3],
    /// Euler degrees, as networked.
    pub rot: [f32; 3],
}

fn vec3(a: [f32; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

impl Pin {
    pub fn pose(&self) -> (Vec3, Vec3) {
        (vec3(self.pos), vec3(self.rot))
    }
}

/// A population-spawned entity of the recording, spawned with its net id.
#[derive(Debug, Clone, Deserialize)]
pub struct WorldPin {
    pub uid: u64,
    pub prefab: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// Seconds after the first player's FinishLoading; `None`: at startup.
    #[serde(default)]
    pub at: Option<f64>,
    /// A junkpile's `SinkAndDestroy`, on the same clock: its `TimeOut` jitter is rolled.
    #[serde(default)]
    pub sink: Option<f64>,
    /// The uids its spawn groups held at the sink.
    #[serde(default)]
    pub sink_group: Vec<u64>,
    /// Alive when the recording's .sav was written but not in it: `enableSaving` off.
    #[serde(default)]
    pub unsaved: bool,
    /// Pin: an unsaved container's items' saved held entities (its contents are not in the save),
    /// from vanilla's `Kill` cascade (tools/replay probe_held.rs).
    #[serde(default)]
    pub held: Vec<u64>,
    /// An unsaved one's first snapshot, hex (`populate::pin_live`).
    #[serde(default)]
    pub snapshot: String,
    /// An unsaved one's parented descendants, parents first.
    #[serde(default)]
    pub children: Vec<ChildPin>,
    /// Its Spawnable.Population (FilenameStringId), from the tap's `spawn` record (tools/replay world.rs).
    #[serde(default)]
    pub population: Option<u32>,
    /// No record has its pose: placed at its SpawnGroup's free point (`spawn_group::pinned`).
    #[serde(default)]
    pub group_spawn: bool,
}

/// A world pin's recorded descendant: its first snapshot (local pose) under `parent`.
#[derive(Debug, Clone, Deserialize)]
pub struct ChildPin {
    pub uid: u64,
    pub prefab: u32,
    pub parent: u64,
    pub snapshot: String,
}

impl WorldPin {
    pub fn pose(&self) -> (Vec3, Vec3) {
        (vec3(self.pos), vec3(self.rot))
    }
}

/// What the recording's server gave (`note.inv` itemid, amount) in reply to one client action
/// on `node` — a PlayerAttack naming it as `hitID`, or a Pickup of it.
#[derive(Debug, Clone, Deserialize)]
pub struct GivePin {
    pub node: u64,
    pub items: Vec<[i32; 2]>,
}

/// A `FireBall` the recording spawned: its spawn position (which impact it came from), when its
/// `Think` first found it stationary and where (rest), and its lifetime — its rolls.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct FirePin {
    pub pos: [f32; 3],
    /// Seconds after spawn; `None`: never at rest in the recording.
    #[serde(default)]
    pub rest_after: Option<f32>,
    #[serde(default)]
    pub rest: Option<[f32; 3]>,
    /// Seconds from spawn to its destroy; `None`: outlived the recording.
    #[serde(default)]
    pub life: Option<f32>,
    /// Its first `Think`, pins'-clock seconds (vanilla's probes); its grid's phase.
    #[serde(default)]
    pub think: Option<f64>,
    /// Vanilla's id (`fireball_unrest`).
    #[serde(default)]
    pub uid: Option<u64>,
    /// Pins'-clock seconds it came to rest (vanilla's probes); beats `rest_after`.
    #[serde(default)]
    pub rest_at: Option<f64>,
}
