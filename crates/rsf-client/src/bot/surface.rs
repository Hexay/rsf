//! The wire surface the bots draw actions from (`data/surface/<build>/surface.json`, format in
//! docs/design/BOTFARM.md) and the coverage that steers them.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::error::{ClientError, Result};

/// Used when `--surface` is missing: the handlers rsf-server ports, same schema.
const FALLBACK: &str = include_str!("fallback-surface.json");

#[derive(Debug, Clone, Deserialize)]
pub struct Surface {
    #[serde(default)]
    pub build: u32,
    #[serde(default)]
    pub rpcs: Vec<RpcEntry>,
    #[serde(default)]
    pub console: Vec<ConsoleEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RpcEntry {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub method: String,
    pub name: String,
    pub id: u32,
    /// `[["MaxDistance", 3.0], ["IsVisible", 3.0], ["FromOwner"]]`.
    #[serde(default)]
    pub guards: Vec<Vec<Value>>,
    #[serde(default)]
    pub args: Vec<ArgRead>,
    #[serde(default)]
    pub proto: Option<String>,
    #[serde(default)]
    pub dynamic: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArgRead {
    pub read: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub dynamic: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConsoleEntry {
    pub name: String,
    #[serde(default)]
    pub admin: bool,
    /// A convar: one optional value; without it the server only prints the value.
    #[serde(default)]
    pub var: bool,
    #[serde(default)]
    pub args: Vec<String>,
}

/// Entries whose arguments only a template can build (structured protos, multi-step state).
const TEMPLATE_ONLY: [&str; 4] = ["DoPlace", "CLProject", "OnProjectileAttack", "DoDeploy"];
/// Handlers that throw (vanilla kicks "RPC Error in X") without state no bot sets up: no saved
/// voicemail yet, no cassette in the recorder, no car on the lift, a lift without its elevator,
/// a vending machine without sell orders, a vendor without its machine, an adaptor's empty
/// `SortSettings`. Each was exercised (batch-1..4) before this list.
const THROWS: [&str; 8] = [
    "IndustrialStorageAdaptor.UpdatedStorageSettings",
    "MobilePhone.ServerDeleteVoicemail",
    "Telephone.ServerDeleteVoicemail",
    "RecorderTool.OnCassetteRecordingEnded",
    "ModularCarGarage.RPC_StartDestroyingChassis",
    "ElevatorLift.Server_RaiseLowerFloor",
    "VendingMachine.BuyItem",
    "TravellingVendor.SV_OpenMenu",
];

impl RpcEntry {
    pub fn key(&self) -> String {
        format!("{}.{}", self.ty, self.name)
    }

    /// Whether the generic argument generators can send it: no template-only flow, no handler
    /// known to throw from a bot's state. A proto argument goes out as an empty message
    /// (`args.rs`), but a melee `PlayerAttack`.
    pub fn generic(&self) -> bool {
        !TEMPLATE_ONLY.contains(&self.name.as_str()) && !THROWS.contains(&self.key().as_str())
    }

    /// The guard's first numeric parameter, e.g. `MaxDistance`'s metres.
    pub fn guard(&self, name: &str) -> Option<f32> {
        self.guards
            .iter()
            .find(|g| g.first().and_then(Value::as_str) == Some(name))
            .map(|g| g.get(1).and_then(Value::as_f64).unwrap_or(0.0) as f32)
    }

    pub fn has_guard(&self, name: &str) -> bool {
        self.guard(name).is_some()
    }

    /// How close the bot stands: inside every distance guard (`MaxDistance`, `IsVisible*`),
    /// 3 m when unguarded.
    pub fn reach(&self) -> f32 {
        self.guards
            .iter()
            .filter(|g| {
                g.first()
                    .and_then(Value::as_str)
                    .is_some_and(|n| n == "MaxDistance" || n.starts_with("IsVisible"))
            })
            .filter_map(|g| g.get(1)?.as_f64())
            .map(|d| d as f32)
            .filter(|d| *d > 0.0)
            .fold(3.0_f32, f32::min)
    }
}

/// The only proto a generic entry can build: a melee `PlayerAttack`.
pub fn is_melee(proto: &str) -> bool {
    proto.rsplit('.').next() == Some("PlayerAttack")
}

impl Surface {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let text = match path {
            Some(p) if p.exists() => std::fs::read_to_string(p)
                .map_err(|e| ClientError::Protocol(format!("{}: {e}", p.display())))?,
            Some(p) => {
                tracing::warn!(path = %p.display(), "no surface.json yet; using the built-in fallback");
                FALLBACK.to_owned()
            }
            None => FALLBACK.to_owned(),
        };
        serde_json::from_str(&text).map_err(|e| ClientError::Protocol(format!("surface: {e}")))
    }

    pub fn rpc_by_name(&self, name: &str) -> Option<&RpcEntry> {
        self.rpcs.iter().find(|r| r.name == name)
    }

    pub fn rpc_name(&self, id: u32) -> Option<&str> {
        self.rpcs.iter().find(|r| r.id == id).map(|r| r.name.as_str())
    }
}

/// Times each surface key (`Type.Name` for an RPC, the command name for console) was exercised.
/// Accepts `["k", …]`, `{"k": n}`, `{"k": {"count": n}}` or those under `"rpc"`/`"console"`.
#[derive(Debug, Clone, Default)]
pub struct Coverage(pub HashMap<String, u64>);

impl Coverage {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let Some(p) = path else {
            return Ok(Self::default());
        };
        let text = std::fs::read_to_string(p)
            .map_err(|e| ClientError::Protocol(format!("{}: {e}", p.display())))?;
        let v: Value = serde_json::from_str(&text)
            .map_err(|e| ClientError::Protocol(format!("coverage: {e}")))?;
        let mut out = HashMap::new();
        collect(&v, &mut out);
        Ok(Self(out))
    }

    pub fn count(&self, key: &str) -> u64 {
        self.0.get(key).copied().unwrap_or(0)
    }
}

fn count_of(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::Bool(b) => Some(u64::from(*b)),
        Value::Object(o) => ["count", "n", "hits", "ok"].iter().find_map(|k| o.get(*k)?.as_u64()),
        _ => None,
    }
}

fn collect(v: &Value, out: &mut HashMap<String, u64>) {
    match v {
        Value::Array(a) => {
            for k in a.iter().filter_map(Value::as_str) {
                *out.entry(k.to_owned()).or_default() += 1;
            }
        }
        Value::Object(o) => {
            for (k, v) in o {
                match count_of(v) {
                    Some(n) => *out.entry(k.clone()).or_default() += n,
                    None => collect(v, out),
                }
            }
        }
        _ => {}
    }
}
