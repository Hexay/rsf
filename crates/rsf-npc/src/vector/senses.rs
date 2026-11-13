//! Senses vectors: `AIBrainSenses.Update` / `AiCaresAbout` / `GetNearest*` (`this` = the senses,
//! a node without net id; owner = `ent`) and `HumanNPC.GetBestTarget`, over [`SenseHost`] on the
//! [`Oracle`]: entity facts from the graph's nodes, the grid's candidates = the recorded
//! `AiCaresAbout` calls, sight (`CanSeeTarget`) and safe zones from the recorded callees.

use std::collections::HashSet;

use rsf_ai::math::V3;
use rsf_vectors::check::Observed;
use rsf_vectors::format::f32_val;
use rsf_vectors::Vector;
use serde_json::{Map, Value};

use super::host_impl::unrecorded;
use super::oracle::Oracle;
use super::value::{f, v3, v3_val};
use crate::host::Host;
use crate::sense_memory::{Seen, SenseMemory};
use crate::sense_query::best_target;
use crate::senses::{Facts, OwnerKind, Params, SenseHost, Senses};

/// A reference to a destroyed entity: no node, `facts` None, encoded null.
const DEAD: u64 = 0;

/// `NPCPlayer` subclasses (`IsNpc`) when the record lacks `IsNpc`.
const NPC_TYPES: &[&str] = &[
    "NPCPlayer", "HumanNPC", "ScientistNPC", "TunnelDweller", "UnderwaterDweller", "BanditGuard", "ScarecrowNPC",
    "GingerbreadNPC", "NPCShopKeeper", "NPCMissionProvider", "NPCSimpleMissionProvider", "NPCTalking", "BasePet",
    "FrankensteinPet",
];

impl Oracle<'_> {
    /// The non-entity `this` node (the senses object).
    fn senses_v(&self, k: &str) -> Option<&Value> {
        self.v.pre.nodes.iter().find(|n| n.id.is_none()).and_then(|n| n.v.get(k)).filter(|x| !x.is_null())
    }

    /// A destroyed entity (vanilla's null) stays in the lists as [`DEAD`].
    fn senses_ids(&self, k: &str) -> Vec<u64> {
        let a = self.senses_v(k).and_then(Value::as_array);
        a.map(|a| a.iter().map(|x| x.as_u64().unwrap_or(DEAD)).collect()).unwrap_or_default()
    }

    fn sf(&self, k: &str) -> f32 {
        self.senses_v(k).map_or(0.0, f)
    }

    fn sb(&self, k: &str) -> bool {
        self.senses_v(k).and_then(Value::as_bool).unwrap_or(false)
    }

    fn senses_from_pre(&self) -> Senses {
        let owner_ty = self.v.pre.node(self.owner).map(|n| n.ty.as_str()).unwrap_or("");
        let p = Params {
            memory_duration: self.sf("MemoryDuration"),
            max_range: self.sf("maxRange"),
            target_lost_range: self.sf("targetLostRange"),
            vision_cone: self.sf("visionCone"),
            check_vision: self.sb("checkVision"),
            check_los: self.sb("checkLOS"),
            ignore_non_vision_sneakers: self.sb("ignoreNonVisionSneakers"),
            listen_range: self.sf("listenRange"),
            hostile_targets_only: self.sb("hostileTargetsOnly"),
            sense_friendlies: self.sb("senseFriendlies"),
            ignore_safe_zone_players: self.sb("ignoreSafeZonePlayers"),
            ignore_tutorial_players: self.sb("ignoreTutorialPlayers"),
            sense_types: self.senses_v("senseTypes").and_then(Value::as_i64).unwrap_or(0) as i32,
            refresh_known_los: self.sb("refreshKnownLOS"),
            known_players_los_interval: self.sf("knownPlayersLOSUpdateInterval"),
            ignore_sneakers_max_distance: self.sf("brain.IgnoreSneakersMaxDistance"),
            ignore_non_vision_max_distance: self.sf("brain.IgnoreNonVisionMaxDistance"),
            owner_kind: if owner_ty == "ScarecrowNPC" { OwnerKind::Scarecrow } else { OwnerKind::Human },
            owner_prefab_id: self.node_v(self.owner, "prefabID").and_then(Value::as_u64).unwrap_or(0) as u32,
        };
        let ents = self.senses_ids("Memory.All.*.Entity");
        let pos = self.senses_v("Memory.All.*.Position").and_then(Value::as_array).cloned().unwrap_or_default();
        let ts = self.senses_v("Memory.All.*.Timestamp").and_then(Value::as_array).cloned().unwrap_or_default();
        let all = ents.iter().enumerate().map(|(i, &e)| Seen {
            ent: e,
            pos: pos.get(i).and_then(v3).unwrap_or_default(),
            ts: ts.get(i).map_or(0.0, f),
        });
        let memory = SenseMemory {
            all: all.collect(),
            players: self.senses_ids("Memory.Players.*"),
            los: self.senses_ids("Memory.LOS.*"),
            targets: self.senses_ids("Memory.Targets.*"),
            threats: self.senses_ids("Memory.Threats.*"),
            friendlies: self.senses_ids("Memory.Friendlies.*"),
        };
        Senses {
            p,
            memory,
            next_update_time: self.sf("nextUpdateTime"),
            next_known_players_los_update_time: self.sf("nextKnownPlayersLOSUpdateTime"),
            last_threat_timestamp: self.sf("LastThreatTimestamp"),
        }
    }
}

impl SenseHost for Oracle<'_> {
    fn time(&self) -> f32 {
        Host::time(self)
    }

    /// The det clock: senses stamps follow DetClock's patched getter (clk), not `rrt`.
    fn realtime(&self) -> f32 {
        self.v.pre.realtime().unwrap_or_else(|| unrecorded("clock"))
    }

    fn owner_pos(&mut self) -> V3 {
        self.position_of(self.owner).unwrap_or_else(|| unrecorded("owner position"))
    }

    fn owner_forward(&mut self) -> V3 {
        crate::nav::Nav::eyes_body_forward(self)
    }

    fn facts(&mut self, id: u64) -> Option<Facts> {
        let n = self.node(id)?;
        let g = |k: &str| n.v.get(k).filter(|x| !x.is_null());
        let ty = n.ty.as_str();
        let player = g("playerFlags").is_some();
        let npc = g("IsNpc").and_then(Value::as_bool).unwrap_or_else(|| NPC_TYPES.contains(&ty));
        Some(Facts {
            pos: g("transform.position").and_then(v3)?,
            health: g("_health").map_or(0.0, f),
            prefab_id: g("prefabID").and_then(Value::as_u64).unwrap_or(0) as u32,
            transfer_protected: g("flags").and_then(Value::as_i64).is_some_and(|x| x & 0x2000_0000 != 0),
            player,
            npc,
            pet: matches!(ty, "BasePet" | "FrankensteinPet"),
            scarecrow: ty == "ScarecrowNPC",
            base_npc: false,
            combat: g("_health").is_some(),
            dead: g("lifestate").and_then(Value::as_i64) == Some(1),
            in_tutorial: false,
            ducked: g("modelState.ducked").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    fn players_in_sphere(&mut self, _pos: V3, _range: f32) -> Vec<u64> {
        let calls = self.v.calls.iter().filter(|c| c.f == "AIBrainSenses.AiCaresAbout");
        calls.filter_map(|c| c.args.get("entity").and_then(Value::as_u64)).collect()
    }

    fn brains_in_sphere(&mut self, _pos: V3, _range: f32) -> Vec<u64> {
        unrecorded("BrainGrid query")
    }

    /// Its own vectors check the filter; here it is a recorded callee.
    fn cares_about_answer(&mut self, id: u64) -> Option<bool> {
        self.leaf("AIBrainSenses.AiCaresAbout", Some(self.owner), &[("entity", Value::from(id))]).as_bool()
    }

    /// Its `SetLOS` is not recorded: `LOS` membership pre → post (the known-players pass after it
    /// re-sets its own from recorded `CanSeeTarget`s).
    fn cares_about_los(&mut self, id: u64) -> Option<bool> {
        let has = |post: bool| {
            let s = if post { &self.v.post } else { &self.v.pre };
            let n = s.nodes.iter().find(|n| n.id.is_none())?;
            Some(n.v.get("Memory.LOS.*")?.as_array()?.iter().any(|x| x.as_u64() == Some(id)))
        };
        let (a, b) = (has(false).unwrap_or(false), has(true));
        b.filter(|&b| b != a)
    }

    fn in_safe_zone(&mut self, id: u64) -> bool {
        self.leaf("BasePlayer.InSafeZone", Some(id), &[]).as_bool().unwrap_or(false)
    }

    fn last_noise(&mut self, id: u64) -> (f32, V3) {
        let t = self.node_v(id, "lastNoiseTime").map(f);
        let at = self.node_v(id, "LastNoisePosition").and_then(v3);
        t.zip(at).unwrap_or_else(|| unrecorded("CanLastNoiseBeHeard"))
    }

    fn is_hostile(&mut self, _id: u64) -> bool {
        unrecorded("IsHostile")
    }

    fn can_see(&mut self, id: u64) -> bool {
        let name = if self.scarecrow { "ScarecrowNPC.CanSeeTarget" } else { "HumanNPC.CanSeeTarget" };
        self.leaf(name, Some(self.owner), &[("entity", Value::from(id))]).as_bool().unwrap_or(false)
    }

    fn memory_is_los(&mut self, m: &SenseMemory, id: u64) -> bool {
        let r = m.is_los(Some(id));
        self.trace.enter("Rust.Ai.SimpleAIMemory.IsLOS", None, &[("ent", Value::from(id))]);
        self.trace.exit(Some(Value::from(r)));
        r
    }

    fn ignore_players(&self) -> bool {
        self.v.pre.s.get("ConVar.AI.ignoreplayers").and_then(Value::as_bool).unwrap_or(false)
    }

    fn accurate_vision_distance(&self) -> bool {
        self.v.pre.s.get("ConVar.AI.accuratevisiondistance").and_then(Value::as_bool).unwrap_or(true)
    }

    fn update_interval(&self) -> f32 {
        self.v.pre.s.get("AIBrainSenses.UpdateInterval").map_or(0.5, f)
    }
}

/// The senses node after the port, under the probe's paths. Starts from `pre`: the node is
/// re-walked, so the config (`Params`, read-only here) and other types' paths come back as well.
fn senses_node(pre: &Map<String, Value>, s: &Senses) -> Map<String, Value> {
    let ids = |l: &[u64]| Value::Array(l.iter().map(|&e| if e == DEAD { Value::Null } else { Value::from(e) }).collect());
    let mut m = pre.clone();
    m.insert("nextUpdateTime".into(), f32_val(s.next_update_time));
    m.insert("nextKnownPlayersLOSUpdateTime".into(), f32_val(s.next_known_players_los_update_time));
    m.insert("LastThreatTimestamp".into(), f32_val(s.last_threat_timestamp));
    m.insert("Memory.All.*.Entity".into(), ids(&s.memory.all.iter().map(|x| x.ent).collect::<Vec<_>>()));
    m.insert("Memory.All.*.Position".into(), Value::Array(s.memory.all.iter().map(|x| v3_val(x.pos)).collect()));
    m.insert("Memory.All.*.Timestamp".into(), Value::Array(s.memory.all.iter().map(|x| f32_val(x.ts)).collect()));
    m.insert("Memory.Players.*".into(), ids(&s.memory.players));
    m.insert("Memory.Targets.*".into(), ids(&s.memory.targets));
    m.insert("Memory.Threats.*".into(), ids(&s.memory.threats));
    m.insert("Memory.Friendlies.*".into(), ids(&s.memory.friendlies));
    m.insert("Memory.LOS.*".into(), sorted_ids(&ids(&s.memory.los)));
    m
}

/// `SimpleAIMemory.LOS` is a HashSet: its enumeration order is compared as a sorted list.
pub fn sorted_ids(v: &Value) -> Value {
    let Some(a) = v.as_array() else { return v.clone() };
    let mut a = a.clone();
    a.sort_by_key(|x| x.as_u64().unwrap_or(0));
    Value::Array(a)
}

/// port: AIBrainSenses.Update
/// Also `AiCaresAbout`, `GetNearest{Player,Threat,Target}` and `HumanNPC.GetBestTarget`.
pub fn run(v: &Vector, probed: &HashSet<String>) -> Result<Observed, String> {
    let owner = v.ent.ok_or("no owner id")?;
    let mut o = Oracle::new(v, probed, owner);
    let mut s = o.senses_from_pre();
    let mut obs = Observed::default();
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Option<Value> {
        o.trace.enter(&v.f, Some(owner), &[]);
        let ret = match v.f.as_str() {
            "AIBrainSenses.Update" => {
                s.update(&mut o);
                None
            }
            "AIBrainSenses.AiCaresAbout" => {
                let e = v.args.get("entity").and_then(Value::as_u64).unwrap_or_else(|| unrecorded("entity arg"));
                Some(Value::from(s.ai_cares_about(e, &mut o)))
            }
            "HumanNPC.GetBestTarget" => Some(get_best_target(&mut o)),
            f => {
                let list = match f {
                    "AIBrainSenses.GetNearestPlayer" => s.memory.players.clone(),
                    "AIBrainSenses.GetNearestThreat" => s.memory.threats.clone(),
                    _ => s.memory.targets.clone(),
                };
                let frac = v.args.get("rangeFraction").map_or(0.0, f32_or_zero);
                Some(s.nearest(&list, frac, &mut o).map_or(Value::Null, Value::from))
            }
        };
        o.trace.exit(ret.clone());
        ret
    }));
    match run {
        Ok(ret) => obs.ret = ret,
        Err(e) => {
            return match e.downcast_ref::<String>() {
                Some(m) if m.starts_with(super::UNRECORDED) => Err(m.clone()),
                _ => std::panic::resume_unwind(e),
            };
        }
    }
    if v.f.starts_with("AIBrainSenses.")
        && let Some(pre) = v.pre.nodes.iter().find(|n| n.id.is_none())
    {
        let mut m = senses_node(&pre.v, &s);
        m.retain(|k, _| pre.v.contains_key(k));
        obs.this_node = Some(m);
    }
    obs.rng = Some(o.rng_state());
    obs.calls = std::mem::take(&mut o.trace.calls);
    Ok(obs)
}

fn f32_or_zero(x: &Value) -> f32 {
    f(x)
}

/// port: HumanNPC.GetBestTarget
fn get_best_target(o: &mut Oracle) -> Value {
    let owner = o.owner;
    let me = o.position_of(owner).unwrap_or_else(|| unrecorded("owner position"));
    let eyes = o.node_v(owner, "eyes.position").and_then(v3).unwrap_or_else(|| unrecorded("eyes.position"));
    let fwd = crate::nav::Nav::eyes_body_forward(o);
    let range = o.node_v(owner, "Brain.SenseRange").map_or(0.0, f);
    let cone = o.node_v(owner, "Brain.VisionCone").map_or(0.0, f);
    let ids = |k: &str| o.node_v(owner, k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).collect::<Vec<_>>()).unwrap_or_default();
    let mut s = Senses::default();
    s.memory.players = ids("Brain.Senses.Memory.Players.*");
    s.memory.los = ids("Brain.Senses.Memory.LOS.*");
    best_target(&s, me, eyes, fwd, range, cone, o).map_or(Value::Null, Value::from)
}
