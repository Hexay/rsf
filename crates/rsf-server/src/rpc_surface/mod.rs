//! Every `[RPC_Server]` method of build 26139947 from the checked-in
//! `data/surface/<build>/surface.json` (`rsre surface`): the conditionals the generated
//! `OnRpcMessage` tests before the call, the handler's reads, and whether it is async. Ported
//! families resolve through [`resolve`]; an unported handler still gets its conditionals and its
//! reads ([`dispatch::unported`]). docs/server/SERVER-NET.md § Client→server RPCs.

pub mod dispatch;
pub mod guards;
pub mod prologue;
pub mod reads;

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use reads::Read;

const SURFACE: &str = include_str!("../../../../data/surface/26139947/surface.json");

/// `BaseEntity.RPC_Server` conditionals.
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
    InputValidation(&'static [Validated]),
}

impl Guard {
    /// `MaxDistance(max)` without `CheckParent`.
    pub const fn distance(max: f32) -> Self {
        Self::MaxDistance { max, check_parent: false }
    }
}

/// A value `InputValidation` reads before the call; float components must be finite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Validated {
    Bool,
    Int32,
    Single,
    Vector3,
    NetworkableId,
}

#[derive(Debug, Clone)]
pub struct RpcDecl {
    /// The declaring class.
    pub class: String,
    /// `Class.Method`, the handler key.
    pub key: &'static str,
    pub method: &'static str,
    pub guards: Vec<Guard>,
    /// The handler's reads up to the first one whose presence or layout is not static.
    pub reads: Vec<Read>,
    /// How many of `reads` come before any return (`guarded` marks the first that may not).
    pub unguarded: usize,
    /// An `async` handler: its exceptions never reach the generated try/catch.
    pub is_async: bool,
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
    args: Vec<RawArg>,
    #[serde(rename = "async", default)]
    is_async: bool,
}

#[derive(Deserialize)]
struct RawArg {
    read: String,
    #[serde(default)]
    dynamic: bool,
    #[serde(default)]
    guarded: bool,
}

fn guard(g: &[Value]) -> Option<Guard> {
    let num = |i: usize| g.get(i).and_then(Value::as_f64);
    Some(match g.first()?.as_str()? {
        "CallsPerSecond" => Guard::CallsPerSecond(num(1)? as u64), // as-ok: JSON decode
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
        "InputValidation" => {
            let types = g.get(1)?.as_array()?;
            let v: Option<Vec<Validated>> = types.iter().map(|t| validated(t.as_str()?)).collect();
            Guard::InputValidation(Box::leak(v?.into_boxed_slice()))
        }
        _ => return None,
    })
}

fn validated(t: &str) -> Option<Validated> {
    Some(match t {
        "Boolean" => Validated::Bool,
        "Int32" => Validated::Int32,
        "Single" => Validated::Single,
        "Vector3" => Validated::Vector3,
        "NetworkableId" => Validated::NetworkableId,
        _ => return None,
    })
}

/// The leading reads whose layout is fixed (`dynamic` marks the first uncertain one).
fn static_reads(args: &[RawArg]) -> Vec<Read> {
    args.iter().map_while(|a| if a.dynamic { None } else { Read::parse(&a.read) }).collect()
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
            let method = &key[r.class.len() + 1..];
            let reads = static_reads(&r.args);
            let unguarded = r.args.iter().take(reads.len()).take_while(|a| !a.guarded).count();
            map.entry(r.id).or_default().push(RpcDecl { class: r.class, key, method, guards, reads, unguarded, is_async: r.is_async });
        }
        map
    })
}

/// The declaration a target of class `chain` (most derived first) dispatches `id` to.
pub fn resolve<S: AsRef<str>>(id: u32, chain: &[S]) -> Option<&'static RpcDecl> {
    let decls = by_id().get(&id)?;
    chain.iter().find_map(|c| decls.iter().find(|d| short_class(&d.class) == c.as_ref()))
}

/// surface.json names a namespaced class in full (`Rust.Ai.Gen2.Cow`); prefab chains carry `Cow`.
fn short_class(class: &str) -> &str {
    class.rsplit_once('.').map_or(class, |(_, s)| s)
}

/// The method an RPC id names (the kick's "RPC Error in <name>"): ids are its `StringPool` hash.
pub fn method_name(id: u32) -> Option<&'static str> {
    by_id().get(&id)?.first().map(|d| d.method)
}
