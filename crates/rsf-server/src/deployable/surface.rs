//! Every `[RPC_Server]` method of build 26139947 with its conditional attributes, from the
//! checked-in `data/surface/<build>/surface.json` (tools/botfarm's surface): the guards the
//! generated `OnRpcMessage` tests before it calls the handler.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

const SURFACE: &str = include_str!("../../../../data/surface/26139947/surface.json");

/// `BaseEntity.RPC_Server` conditionals. `InputValidation` (NaN/∞ arguments) is not modelled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Guard {
    CallsPerSecond(u64),
    IsVisible(f32),
    IsVisibleTwoWay(f32),
    MaxDistance { max: f32, check_parent: bool },
    FromOwner,
    IsActiveItem,
    FromMounted,
    FromOwnerOrMounted,
}

#[derive(Debug, Clone)]
pub struct RpcDecl {
    /// The declaring class.
    pub class: String,
    /// `Class.Method`, the handler key.
    pub key: &'static str,
    pub guards: Vec<Guard>,
}

#[derive(Deserialize)]
struct Raw {
    rpcs: Vec<RawRpc>,
}

#[derive(Deserialize)]
struct RawRpc {
    #[serde(rename = "type")]
    class: String,
    method: String,
    id: u32,
    guards: Vec<Vec<Value>>,
}

fn guard(g: &[Value]) -> Option<Guard> {
    let num = |i: usize| g.get(i).and_then(Value::as_f64);
    Some(match g.first()?.as_str()? {
        "CallsPerSecond" => Guard::CallsPerSecond(num(1)? as u64),
        "IsVisible" => Guard::IsVisible(num(1)? as f32),
        "IsVisibleTwoWay" => Guard::IsVisibleTwoWay(num(1)? as f32),
        "MaxDistance" => Guard::MaxDistance {
            max: num(1)? as f32,
            check_parent: g.get(2).and_then(Value::as_str) == Some("CheckParent=True"),
        },
        "FromOwner" => Guard::FromOwner,
        "IsActiveItem" => Guard::IsActiveItem,
        "FromMounted" => Guard::FromMounted,
        "FromOwnerOrMounted" => Guard::FromOwnerOrMounted,
        _ => return None,
    })
}

/// RPC id → its declarations (one per declaring class).
pub fn by_id() -> &'static HashMap<u32, Vec<RpcDecl>> {
    static TABLE: OnceLock<HashMap<u32, Vec<RpcDecl>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let raw: Raw = serde_json::from_str(SURFACE).unwrap_or_else(|e| {
            tracing::error!("embedded surface.json: {e}");
            Raw { rpcs: Vec::new() }
        });
        let mut map: HashMap<u32, Vec<RpcDecl>> = HashMap::new();
        for r in raw.rpcs {
            let mut guards: Vec<Guard> = r.guards.iter().filter_map(|g| guard(g)).collect();
            // The generated OnRpcMessage tests CallsPerSecond before every other conditional.
            guards.sort_by_key(|g| !matches!(g, Guard::CallsPerSecond(_)));
            let key: &'static str = Box::leak(format!("{}.{}", r.class, r.method).into_boxed_str());
            map.entry(r.id).or_default().push(RpcDecl { class: r.class, key, guards });
        }
        map
    })
}

/// The declaration a target of class `chain` (most derived first) dispatches `id` to.
pub fn resolve(id: u32, chain: &[String]) -> Option<&'static RpcDecl> {
    let decls = by_id().get(&id)?;
    chain.iter().find_map(|c| decls.iter().find(|d| &d.class == c))
}
