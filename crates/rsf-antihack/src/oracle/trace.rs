//! The oracle trace: tools/ahtap's JSON lines (vanilla's per-tick and per-finalize AntiHack inputs
//! and verdicts) merged with ah-fuzz's labels, gzipped. Floats travel as their IEEE bits.
//! Schema: docs/antihack/ANTIHACK.md.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;

use rsf_physics::{Vec3, v3};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// An `f32` serialised as its bit pattern.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct B(pub f32);

impl Serialize for B {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i32(self.0.to_bits() as i32)
    }
}

impl<'de> Deserialize<'de> for B {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(B(f32::from_bits(i32::deserialize(d)? as u32)))
    }
}

pub type V = [B; 3];

pub fn vec(v: &V) -> Vec3 {
    v3(v[0].0, v[1].0, v[2].0)
}

pub fn bits(v: Vec3) -> V {
    [B(v.x), B(v.y), B(v.z)]
}

/// One tick through `BasePlayer.OnReceiveTick`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Recv {
    pub f: u64,
    pub t: B,
    pub id: u64,
    /// ah-fuzz's tick number (`inputState.mouseDelta.z`), -1 without input.
    pub seq: i64,
    pub pos: V,
    pub eye: V,
    pub ms: i32,
    pub duck: B,
    pub btn: i32,
    pub par: u64,
    pub stall: u8,
    /// Reached `UpdatePositionFromTick` (awake, alive, not loading).
    pub reach: u8,
    /// Appended to the tick path.
    pub add: u8,
    /// The tick path's end before this tick.
    pub end: V,
    /// `TickDeltaTime` when it arrived.
    pub dt: B,
    pub sleep: u8,
    pub dead: u8,
    /// `[TickDistancePausetime, LastInAirTime, IsInAir]` before the tick.
    pub ps: [B; 3],
}

/// One player's `ServerFinalizePlayers` entry: the batch, its verdict and the AntiHack state
/// before (`pre_*`) and after validation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Fin {
    pub f: u64,
    pub t: B,
    pub id: u64,
    pub dt: B,
    /// `PositionChange`: 0 Same, 1 Valid, 2 Invalid.
    pub chg: u8,
    /// `[start, tick…]`.
    pub pts: Vec<V>,
    /// `PlayerLocalPos`: the frame-start position (where an Invalid is forced back to).
    pub lp: V,
    /// `transform.position` after validation (differs from `lp` after a flyhack rewind).
    pub tp: V,
    pub ms: i32,
    pub duck: B,
    pub swim: u8,
    pub lad: u8,
    pub pf: i64,
    /// `[WaterFactor, ClothingMoveSpeedReduction, ClothingWaterSpeedBonus, WeaponMoveSpeedScale,
    /// ModifiersMovementMultiplier, MovementModify.drag]`.
    pub cs: [B; 6],
    pub rtc: u32,
    pub mnt: u8,
    pub parent: u8,
    #[serde(default)]
    pub pre_ps: Option<[B; 7]>,
    #[serde(default)]
    pub pre_nc: Option<[B; 2]>,
    #[serde(default)]
    pub pre_sp: Option<[B; 4]>,
    #[serde(default)]
    pub pre_fl: Option<[B; 9]>,
    pub ps: [B; 7],
    pub nc: [B; 2],
    pub sp: [B; 4],
    pub fl: [B; 9],
    /// `[IsSwimming, IsOnLadder, WaterFactor]` as ValidateMoves read them; `swim`/`lad`/`cs[0]`
    /// are re-cached at the new position. Older traces lack it (see `replay`).
    #[serde(default)]
    pub vs: Option<[B; 3]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Vio {
    pub f: u64,
    pub t: B,
    pub id: u64,
    #[serde(rename = "type")]
    pub kind: i32,
    pub amt: B,
    pub lvl: B,
    pub col: String,
    pub tp: V,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ter {
    pub f: u64,
    pub t: B,
    pub id: u64,
    pub pos: V,
    #[serde(rename = "in")]
    pub inside: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "k")]
pub enum Event {
    #[serde(rename = "hdr")]
    Header {
        convars: BTreeMap<String, String>,
        #[serde(default)]
        meta: BTreeMap<String, String>,
    },
    #[serde(rename = "recv")]
    Recv(Recv),
    #[serde(rename = "fin")]
    Fin(Box<Fin>),
    #[serde(rename = "vio")]
    Vio(Vio),
    #[serde(rename = "ter")]
    Ter(Ter),
    #[serde(rename = "kick")]
    Kick { f: u64, id: u64, reason: String },
    /// ah-fuzz: the scenario that starts at tick `seq`.
    #[serde(rename = "mark")]
    Mark { seq: i64, label: String },
    /// ah-fuzz: a ForcePosition RPC received after sending tick `seq`.
    #[serde(rename = "force")]
    Force { seq: i64, pos: V },
    /// ah-fuzz: our player's entity id (the trace's player).
    #[serde(rename = "own")]
    Own { id: u64 },
}

pub fn read_jsonl(r: impl Read) -> Result<Vec<Event>, String> {
    let mut out = Vec::new();
    for (n, line) in BufReader::new(r).lines().enumerate() {
        let line = line.map_err(|e| format!("line {}: {e}", n + 1))?;
        if line.trim().is_empty() {
            continue;
        }
        // A server killed mid-write leaves a torn last line; stop there.
        match serde_json::from_str(&line) {
            Ok(e) => out.push(e),
            Err(e) if e.is_eof() => break,
            Err(e) => return Err(format!("line {}: {e}", n + 1)),
        }
    }
    Ok(out)
}

/// Reads a `.jsonl` or `.jsonl.gz` trace.
pub fn load(path: &Path) -> Result<Vec<Event>, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let events = if path.extension().is_some_and(|x| x == "gz") {
        read_jsonl(flate2::read::GzDecoder::new(f))
    } else {
        read_jsonl(f)
    };
    events.map_err(|e| format!("{}: {e}", path.display()))
}

pub fn save_gz(path: &Path, events: &[Event]) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut gz = flate2::write::GzEncoder::new(f, flate2::Compression::best());
    for e in events {
        let line = serde_json::to_string(e).map_err(|e| e.to_string())?;
        writeln!(gz, "{line}").map_err(|e| e.to_string())?;
    }
    gz.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// Tick numbers per ah-fuzz run.
pub const RUN_SEQ: i64 = 1_000_000;

/// Merges a server tap with ah-fuzz's client log: keeps the client's own player only and puts
/// each label before the tick it starts at.
pub fn pack(server: Vec<Event>, client: Vec<Event>) -> Result<Vec<Event>, String> {
    let own = client
        .iter()
        .find_map(|e| match e {
            Event::Own { id } => Some(*id),
            _ => None,
        })
        .ok_or("client log names no own player")?;
    let mut marks: BTreeMap<i64, Vec<Event>> = BTreeMap::new();
    let mut forces = Vec::new();
    for e in client {
        match &e {
            Event::Mark { seq, .. } => marks.entry(*seq).or_default().push(e),
            Event::Force { .. } => forces.push(e),
            _ => {}
        }
    }
    // ah-fuzz numbers run R's ticks from R * 1e6; the run's frames are those its ticks span,
    // plus a second (64 frames is one terrain slice) for the kick that follows the last one.
    let base = marks.keys().next().copied().unwrap_or(0) / RUN_SEQ * RUN_SEQ;
    let ours = |e: &Event| matches!(e, Event::Recv(r) if r.id == own && (base..base + RUN_SEQ).contains(&r.seq));
    let frames: Vec<u64> = server
        .iter()
        .filter(|e| ours(e))
        .filter_map(|e| match e {
            Event::Recv(r) => Some(r.f),
            _ => None,
        })
        .collect();
    let (first, last) = match (frames.first(), frames.last()) {
        (Some(&a), Some(&b)) => (a, b + 256),
        _ => return Err("no ticks of this run in the server tap".into()),
    };
    let mut out = vec![Event::Own { id: own }];
    for e in server {
        let in_window = |f: u64| (first..=last).contains(&f);
        let keep = match &e {
            Event::Header { .. } => true,
            Event::Recv(r) => {
                if ours(&e)
                    && let Some(m) = marks.remove(&r.seq)
                {
                    out.extend(m);
                }
                ours(&e)
            }
            Event::Fin(f) => f.id == own && in_window(f.f),
            Event::Vio(v) => v.id == own && in_window(v.f),
            Event::Ter(t) => t.id == own && in_window(t.f),
            Event::Kick { id, f, .. } => *id == own && in_window(*f),
            _ => false,
        };
        if keep {
            out.push(e);
        }
    }
    out.extend(forces);
    Ok(out)
}
