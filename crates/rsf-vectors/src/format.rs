//! One vector per line of `data/vectors/<Type.Method>.jsonl`.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vector {
    #[serde(rename = "fn")]
    pub f: String,
    /// Net id of `this`; null for statics and non-networkables.
    pub ent: Option<u64>,
    /// Parameters (and `watch` paths) by name, read at entry.
    #[serde(default)]
    pub args: Map<String, Value>,
    /// Absent: void or not recorded; null: the call threw or returned null.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ret: Option<Value>,
    /// What the call handed back through `out` and `ref` params (captures since 2026-12-13).
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub out: Map<String, Value>,
    /// A Save override's `info.msg` after the call (base64 `ProtoBuf.Entity`); its entry form is
    /// the SaveInfo arg's `msg` ([`Vector::save_info`]). Captures before 2026-11-23 lack both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msg: Option<String>,
    pub pre: Snap,
    /// Build inputs that are no node of `pre`, never compared ([`crate::around`], `replay vectors --around`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub around: Vec<Node>,
    pub post: Snap,
    /// Direct probed callees in call order (vanilla's probe set: a callee not probed is invisible).
    #[serde(default)]
    pub calls: Vec<Call>,
    /// Some callee was over its probe cap: `calls` is incomplete, don't compare it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
    /// Made by the Mono oracle (docs/oracle/BATCH.md): `post` holds only fields it read back, so node saves
    /// are build inputs, never compared.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub oracle: bool,
    /// The tap's value encoding: below 3 (no key) a `null` may be a value it couldn't record ([`crate::lost`]), from 3
    /// on that is a `{"$unrecorded": type}` marker and `null` means null (docs/net/PROBES.md § Record).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub enc: u8,
    /// The map vanilla ran on; captures before 2026-12-13 lack it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<MapId>,
    /// Callees the capture may have lost to inlining: not in `calls`, yet vanilla may have called them. Sets `partial`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unrecorded: Vec<String>,
    /// The state generator's own label for a state it made (Seen, Range, Edge, Guess).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// A made state's tier ([`crate::tier::Corpus::judge`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judged: Option<crate::tier::Tier>,
    /// `<run>#<seq>`.
    #[serde(default)]
    pub src: String,
    /// The directory [`load`] read it from: with the run, its capture (run names repeat across dirs).
    #[serde(skip)]
    pub dir: std::path::PathBuf,
    /// The record has `"ret": null`, which `ret` can't tell from an absent one.
    #[serde(skip)]
    pub null_ret: bool,
    /// What [`crate::lost::drop`] took out of `pre`.
    #[serde(skip)]
    pub lost: Vec<crate::lost::Lost>,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// `World.Size`, `World.Seed`, `World.Name`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MapId {
    pub size: u32,
    pub seed: u32,
    pub level: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Snap {
    /// `this` first, then the graph in breadth-first order.
    #[serde(default)]
    pub nodes: Vec<Node>,
    /// Static paths.
    #[serde(default)]
    pub s: Map<String, Value>,
    /// Entry only: `[Time.time bits, realtimeSinceStartup bits, frameCount]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clk: Option<(Value, Value, i64)>,
    /// Entry only: Unity's own `realtimeSinceStartup` bits (the wall clock even under det mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rrt: Option<Value>,
    /// `UnityEngine.Random.state` words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rng: Option<[i64; 4]>,
    /// Entry only: `Time.deltaTime` bits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dt: Option<Value>,
    /// Entry only: `Time.fixedTime` bits (the fixed-step phase; captures since 2026-12-13).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fxt: Option<Value>,
    /// Entry only: `Time.timeAsDouble` bits (16 hex digits; `clk` holds only the float).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tdbl: Option<Value>,
    /// Entry only: the `PlayerNameID`s in vanilla's pool as the call starts (a `save` probe's, since 2026-12-22).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    pub id: Option<u64>,
    #[serde(rename = "type")]
    pub ty: String,
    /// `state` paths (and `@Base` fields) by name.
    pub v: Map<String, Value>,
    /// Pending invoke method names, sorted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inv: Option<Vec<String>>,
    /// `save = true` probes: base64 of the entity's disk `Save()` (`ProtoBuf.Entity`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<String>,
    /// `cachedTime.RealTimeSinceStartup` bits of that `Save()` (captures since 2026-12-22).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_rt: Option<Value>,
    /// Pre only, a saved player's: its `Connection.info`, from the run's tap ([`crate::client_info`]). Absent: not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<crate::client_info::Info>,
    /// Post only: the call killed it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub destroyed: bool,
    /// A component node (no net id): the entity it hangs under (`GetComponentInParent<BaseEntity>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<u64>,
    /// … and the member path from that entity that reaches it (`myAI.leftGun`). Absent on a
    /// component no path reaches and on a plain-class `this`, which is recorded by value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

impl Node {
    /// A located component: (host net id, member path).
    pub fn part(&self) -> Option<(u64, &str)> {
        if self.id.is_some() {
            return None;
        }
        Some((self.host?, self.at.as_deref()?))
    }
}

/// The tap's marker for a value it couldn't record (docs/net/PROBES.md § Record).
pub fn unrecorded(v: &Value) -> bool {
    v.get("$unrecorded").is_some()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Call {
    #[serde(rename = "fn")]
    pub f: String,
    pub ent: Option<u64>,
    #[serde(default)]
    pub args: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ret: Option<Value>,
    /// `Random.state` after the call, when the callee's own probe records `rng`: a port that
    /// answers a drawing callee from the record resumes from it. Not compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rng: Option<[i64; 4]>,
    /// What it handed back through `out` and `ref` params. Not compared.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub out: Map<String, Value>,
    /// Recorded past its own limit: args, return and `out` only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub light: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub threw: bool,
    /// Its signature has `out` or `ref` params whose values the recording lacks: no answer for a port that needs them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub out_lost: bool,
}

impl Vector {
    /// `this`'s entry node.
    pub fn this(&self) -> Option<&Node> {
        self.pre.nodes.first()
    }

    /// The recorded `BaseNetworkable.SaveInfo` arg (`{forDisk, forTransfer, forConnection, time,
    /// frame, msg}`, docs/net/PROBES.md § Record), when the fn takes one.
    pub fn save_info(&self) -> Option<&Map<String, Value>> {
        self.args.values().filter_map(Value::as_object).find(|o| o.contains_key("forDisk") && o.contains_key("forConnection"))
    }

    /// The recorded `BaseNetworkable.LoadInfo` arg (`{fromDisk, fromCopy, fromTransfer, msg}`), when
    /// the fn takes one: `msg` is the record being loaded.
    pub fn load_info(&self) -> Option<&Map<String, Value>> {
        self.args.values().filter_map(Value::as_object).find(|o| o.contains_key("fromDisk") && o.contains_key("msg"))
    }

    /// The SaveInfo's connection's player (a graph root, so the bench can lend it the connection).
    pub fn save_viewer(&self) -> Option<u64> {
        self.save_info()?.get("forConnection")?.get("player")?.as_u64()
    }
}

impl Snap {
    pub fn node(&self, id: u64) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == Some(id))
    }

    /// The component node at `at` under entity `host`.
    pub fn part(&self, host: u64, at: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.part() == Some((host, at)))
    }

    pub fn delta_time(&self) -> Option<f32> {
        self.dt.as_ref().and_then(f32_of)
    }

    pub fn realtime(&self) -> Option<f32> {
        self.clk.as_ref().and_then(|c| f32_of(&c.1))
    }

    pub fn time(&self) -> Option<f32> {
        self.clk.as_ref().and_then(|c| f32_of(&c.0))
    }

    pub fn frame(&self) -> Option<i64> {
        self.clk.as_ref().map(|c| c.2)
    }
}

pub fn load(path: &Path) -> Result<Vec<Vector>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .enumerate()
        .map(|(i, l)| parse(l, path.parent().unwrap_or(Path::new(""))).map_err(|e| format!("{}:{}: {e}", path.display(), i + 1)))
        .collect()
}

/// One line of a vector file in `dir`.
pub fn parse(line: &str, dir: &Path) -> Result<Vector, String> {
    let mut v: Vector = serde_json::from_str(line).map_err(|e| e.to_string())?;
    v.dir = dir.to_path_buf();
    // a callee's null matches the text too, so the record decides
    v.null_ret = v.ret.is_none() && (line.contains("\"ret\":null") || line.contains("\"ret\": null")) && {
        let top: Map<String, Value> = serde_json::from_str(line).map_err(|e| e.to_string())?;
        top.get("ret").is_some_and(Value::is_null)
    };
    crate::killed::pair(&mut v);
    crate::lost::drop(&mut v);
    crate::born::name(&mut v);
    Ok(v)
}

/// A probe float: its bits as `"0x3f800000"`.
pub fn f32_of(v: &Value) -> Option<f32> {
    let s = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(s, 16).ok().map(f32::from_bits)
}

pub fn f32_val(f: f32) -> Value {
    Value::String(format!("0x{:08x}", f.to_bits()))
}
