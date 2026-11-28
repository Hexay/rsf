//! The oracle's locomotion: the life's `RustNavMeshAgent` run by ours (`agent`) on its own copy of
//! the query-time navmesh, frame by frame between vanilla's records. Per det frame: the FSM's
//! records, then the agent tick, then the root-motion player's `PlayServerTick` (its clip end
//! unpauses the agent); tile edits land in the frame NavTap stamped (ai-lives).

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use rsf_nav::NavMesh;
use rsf_nav::replay::{self, NavRec};
use serde_json::Value;

use super::record::{Rec, f32_hex};
use crate::agent::tick::Frame;
use crate::agent::{Agent, Params};

/// What every life's locomotion shares: vanilla's library, the det start navmesh, its edits and
/// the frame clock.
pub struct World {
    pub lib: PathBuf,
    pub navmesh: PathBuf,
    pub edits: Vec<NavRec>,
    /// `Time.smoothDeltaTime` by frame.
    pub smooth_dt: BTreeMap<u64, f32>,
    /// Debugging: vanilla's agent at each (entity, frame) tick entry (`RSF_AI_TICKS`, the
    /// capture's `RustNavMeshAgent.Tick` lines).
    pub expect: HashMap<(u64, u64), Expect>,
}

/// Vanilla's agent at a tick's entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Expect {
    pub next: [u32; 3],
    pub position: [u32; 3],
    pub rotation: [u32; 4],
    pub following: bool,
    pub speed: u32,
}

impl Expect {
    fn of(a: &Agent) -> Self {
        Expect {
            next: a.next.map(f32::to_bits),
            position: a.position.map(f32::to_bits),
            rotation: a.rotation.map(f32::to_bits),
            following: a.following,
            speed: a.speed.to_bits(),
        }
    }
}

/// `RSF_AI_TICKS`' records of `ents`.
pub fn expectations(path: &str, ents: &[u64]) -> HashMap<(u64, u64), Expect> {
    use std::io::BufRead;
    let mut m = HashMap::new();
    let Ok(f) = std::fs::File::open(path) else { return m };
    let keys: Vec<String> = ents.iter().map(|e| format!("\"ent\":{e},")).collect();
    for line in std::io::BufReader::new(f).lines().map_while(Result::ok) {
        if !keys.iter().any(|k| line.contains(k.as_str())) {
            continue;
        }
        let Some(r) = Rec::parse(&line) else { continue };
        let bits = |k: &str| r.pre_v3(k).map(|v| v.map(f32::to_bits));
        let (Some(e), Some(f), Some(next), Some(position)) =
            (r.ent, r.frame, bits("_nextPositionNS.Value"), bits("baseEntity.transform.position"))
        else {
            continue;
        };
        let following = b(&r, "followingPath");
        let speed = r.pre_f32("currentSpeed").unwrap_or(0.0).to_bits();
        let rot = r.pre.get("baseEntity.transform.rotation").and_then(Value::as_array);
        let rot: Option<Vec<u32>> = rot.and_then(|a| a.iter().map(|x| f32_hex(x).map(f32::to_bits)).collect());
        let Some(rotation) = rot.and_then(|v| <[u32; 4]>::try_from(v).ok()) else { continue };
        m.insert((e, f), Expect { next, position, rotation, following, speed });
    }
    m
}

impl World {
    /// None when the library, the navmesh or the data is missing.
    pub fn load(lib: PathBuf, navmesh: PathBuf, nav_jsonl: &str, clock_jsonl: &str) -> Option<World> {
        if !lib.exists() || !navmesh.exists() {
            return None;
        }
        let edits = replay::from_save(replay::records(nav_jsonl)).into_iter().filter(|r| replay::is_change(&r.name)).collect();
        let smooth_dt = clock_jsonl
            .lines()
            .filter_map(|l| {
                let j: Value = serde_json::from_str(l).ok()?;
                Some((j.get("frame")?.as_u64()?, f32_hex(j.get("sdt")?)?))
            })
            .collect();
        Some(World { lib, navmesh, edits, smooth_dt, expect: HashMap::new() })
    }
}

pub struct Loco<'w> {
    pub nav: NavMesh,
    w: &'w World,
    next_edit: usize,
    pub agent: Agent,
    /// The last frame whose agent tick ran.
    pub done: u64,
    pub dt: f32,
    ent: u64,
    /// The first frame ours' agent differed from `World::expect`.
    pub diverged: Option<String>,
}

fn b(r: &Rec, k: &str) -> bool {
    r.pre.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// The agent's prefab fields from its first `RustNavMeshAgent.Tick` record.
pub fn params(r: &Rec) -> Option<Params> {
    let f = |k: &str| r.pre_f32(k);
    let i = |k: &str| r.pre.get(k).and_then(Value::as_i64).unwrap_or(0) as i32;
    Some(Params {
        speeds: [f("sneakSpeed")?, f("walkSpeed")?, f("jogSpeed")?, f("runSpeed")?, f("sprintSpeed")?, f("fullSprintSpeed")?],
        acceleration: f("_acceleration.DefaultValue")?,
        deceleration: f("deceleration.DefaultValue")?,
        emergency_deceleration: f("emergencyDeceleration")?,
        angular_speed: f("_angularSpeed")?,
        max_turn_radius: f("maxTurnRadius")?,
        base_offset: f("_baseOffset")?,
        // TODO: the prefab's _desiredSpeed (Gen1 reads it from truth npcs.json)
        desired_speed: 0.0,
        can_steer: b(r, "canSteer"),
        let_unity_move: b(r, "letUnityMoveAgentIfPossible"),
        agent_type_radius: 0.5,
        can_swim: b(r, "canSwim"),
        can_open_doors: b(r, "canOpenDoors"),
        minimum_gait: i("minimumGait"),
        stopping_distance: f("_stoppingDistance")?,
        update_position: b(r, "_updatePosition"),
        update_rotation: b(r, "_updateRotation"),
        npc_doors_open_for_entity: b(r, "npcDoorsOpenForEntity"),
        // the prefab's, from gen2.json (ai-gen2-fill); a probe capture lacks it: the C# initializer
        desired_swim_depth: f("desiredSwimDepth.DefaultValue").unwrap_or(0.7),
        swim_speed: f("swimSpeed").unwrap_or(0.6),
        swim_sprint_speed: f("swimSprintSpeed").unwrap_or(0.89),
    })
}

impl<'w> Loco<'w> {
    /// The agent born at `birth` (its first FSM record: the owner's pose), its navmesh caught up
    /// to that record.
    pub fn new(w: &'w World, p: Params, birth: &Rec, dt: f32) -> Result<Self, String> {
        let mut nav = NavMesh::load(&w.lib, &w.navmesh, 1)?;
        let pos = birth.pre_v3("Owner.transform.position").ok_or("birth pose")?;
        let rot = birth.pre.get("Owner.transform.rotation").and_then(Value::as_array).ok_or("birth rotation")?;
        let rot: Vec<f32> = rot.iter().filter_map(f32_hex).collect();
        let rot: [f32; 4] = rot.try_into().map_err(|_| "birth rotation")?;
        let mut next_edit = 0;
        while let Some(e) = w.edits.get(next_edit).filter(|e| e.seq < birth.seq) {
            replay::apply(&mut nav, &e.name, &e.v);
            next_edit += 1;
        }
        let agent = Agent::new(&nav, p, pos, rot);
        let ent = birth.ent.unwrap_or(0);
        Ok(Loco { agent, nav, w, next_edit, done: birth.frame.unwrap_or(0).saturating_sub(1), dt, ent, diverged: None })
    }

    fn apply_while(&mut self, pred: impl Fn(&NavRec) -> bool) {
        while let Some(e) = self.w.edits.get(self.next_edit).filter(|e| pred(e)) {
            replay::apply(&mut self.nav, &e.name, &e.v);
            self.next_edit += 1;
        }
    }

    /// The navmesh changes vanilla made before call `seq`.
    pub fn edits_before(&mut self, seq: u64) {
        self.apply_while(|e| e.seq < seq);
    }

    /// The agent tick of frame `f` (its frame's edits landed first).
    pub fn tick(&mut self, f: u64, time: f32) {
        self.apply_while(|e| e.frame.is_some_and(|x| x <= f));
        if self.diverged.is_none()
            && let Some(want) = self.w.expect.get(&(self.ent, f))
        {
            let ours = Expect::of(&self.agent);
            if &ours != want {
                self.diverged = Some(format!("frame {f}: agent {ours:?}, vanilla {want:?}"));
            }
        }
        let smooth_dt = self.w.smooth_dt.get(&f).copied().unwrap_or(self.dt);
        self.agent.tick(&self.nav, Frame { dt: self.dt, smooth_dt, time });
        self.done = f;
    }
}
