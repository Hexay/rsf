use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

/// One tick as the server reads it (`rsf_server::clocks::pins::Tick`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Tick {
    pub t: f64,
    /// Vanilla's `Time.time` (f32 bits).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tt: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dt: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s0: Option<[u32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aim0: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target0: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fwd: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sense: Option<[u64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark_target: Option<[u64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fsm: Option<[u64; 2]>,
    /// gen2_state: rewritten at the window's start mark ([`super::start_rewrites`]), with the pose then.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub start: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark_pos: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark_rot: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interest: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damp: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<(String, u32, bool)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unsaved: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rt: Option<u32>,
    /// save_rt: how many `frames` dts the file holds before this record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fi: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub var: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rot: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<[u64; 2]>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub seen: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rts: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q: Option<[u32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub v: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w: Option<[u32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rid: Option<u32>,
    /// inventory: the last packet vanilla read before the run ([`crate::inventory_runs`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<f64>,
    /// inventory: `t`, for the server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ran: Option<f64>,
}

/// Each kind's ticks per key (JSON object keys: the numbers as strings).
pub type Kinds<'a> = BTreeMap<&'a str, BTreeMap<u64, Vec<Tick>>>;

/// The pins' `clock_ticks` object, serialized as it is: tens of MB of ticks, too many to build
/// as a `serde_json::Value` first.
#[derive(Debug, Serialize)]
pub struct ClockTicks<'a> {
    #[serde(flatten)]
    pub kinds: Kinds<'a>,
    /// The other keys; one set here replaces a kind of that name.
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

impl<'a> ClockTicks<'a> {
    pub fn new(kinds: Kinds<'a>) -> Self {
        Self { kinds, extra: BTreeMap::new() }
    }

    pub fn set(&mut self, key: &str, value: Value) {
        self.kinds.remove(key);
        self.extra.insert(key.to_owned(), value);
    }

    /// `key`'s ticks as JSON (null when there are none).
    pub fn kind(&self, key: &str) -> Value {
        self.kinds.get(key).map_or(Value::Null, |k| serde_json::to_value(k).unwrap_or(Value::Null))
    }

    /// A key [`set`](Self::set) stored (`frames`, `frame_runs`, …), if any.
    pub fn extra(&self, key: &str) -> Option<&Value> {
        self.extra.get(key)
    }
}
