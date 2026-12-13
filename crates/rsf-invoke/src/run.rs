//! One vector's call: where each param's value is recorded, and what the call left there.
//! A value with no recorded source is an error naming the gap, never a default.

use std::collections::BTreeMap;

use rsf_vectors::Vector;
use rsf_vectors::format::Node;
use rsf_vectors::reason;
use serde_json::{Map, Value};

pub use crate::dec::Dec;

pub type Call = fn(&mut Cx) -> Result<(), String>;

/// A port's row: its invoker, or why it has none (`no-invoker: …`, `no-decoder: …`).
pub struct Invoker {
    pub tag: &'static str,
    pub site: &'static str,
    /// Its params' names, camelCase.
    pub params: &'static [&'static str],
    pub call: Result<Call, &'static str>,
}

/// The fields of a struct the fn can reach.
#[derive(Debug, Clone, Copy)]
pub enum Need {
    All,
    Only(&'static [&'static str]),
}

pub const ALL: Need = Need::All;

impl Need {
    fn has(self, f: &str) -> bool {
        match self {
            Self::All => true,
            Self::Only(l) => l.contains(&f),
        }
    }
}

/// Where a value is recorded: itself, or the fields under a prefix of a node.
#[derive(Debug, Clone)]
pub enum At {
    Val { v: Value, node: Option<(usize, String)> },
    /// Node index and the path prefix its fields hang under (`""` = the node's own).
    Fields { node: usize, prefix: String },
}

/// Node index → the fields the call left, by vanilla name.
pub type Out = BTreeMap<usize, Map<String, Value>>;

pub struct Cx<'v> {
    pub v: &'v Vector,
    params: &'static [&'static str],
    pub out: Out,
    pub ret: Option<Value>,
}

/// `<LastNoisePosition>k__BackingField`, `__sync_Genes`, `_health`, `last_noise` → one spelling.
fn plain(s: &str) -> String {
    let s = s.strip_prefix('<').and_then(|r| r.strip_suffix(">k__BackingField")).unwrap_or(s);
    let s = s.strip_prefix("__sync_").or_else(|| s.strip_prefix("m_")).unwrap_or(s);
    s.chars().filter(|c| *c != '_').flat_map(char::to_lowercase).collect()
}

/// Params that are the callee's own entity's id.
const SELF_ID: &[&str] = &["this", "id", "me", "selfId"];

impl<'v> Cx<'v> {
    pub fn new(v: &'v Vector, params: &'static [&'static str]) -> Self {
        Self { v, params, out: Out::new(), ret: None }
    }

    fn this(&self) -> Option<usize> {
        let n = self.v.pre.nodes.first()?;
        (n.id == self.v.ent || n.id.is_none()).then_some(0)
    }

    fn node(&self, i: usize) -> Option<&'v Node> {
        self.v.pre.nodes.get(i)
    }

    /// The node an entity reference names.
    fn by_id(&self, v: &Value) -> Option<usize> {
        let id = v.as_u64()?;
        self.v.pre.nodes.iter().position(|n| n.id == Some(id))
    }

    /// Vanilla's arg `name` stands for: by name, else by position when ours' params without a
    /// recorded name are exactly as many as vanilla's args without one of ours.
    fn arg(&self, name: &str) -> Option<&'v Value> {
        if let Some(v) = self.v.args.get(name) {
            return Some(v);
        }
        let vanilla = rsf_vectors::arg_names::signature(&self.v.f, &self.v.args)?;
        let left: Vec<&&str> = vanilla.iter().filter(|n| !self.params.contains(n)).collect();
        let ours: Vec<&&str> = self.params.iter().filter(|p| **p != "self" && !self.v.args.contains_key(**p) && !self.held(p)).collect();
        if left.len() != ours.len() {
            return None;
        }
        let i = ours.iter().position(|p| **p == name)?;
        self.v.args.get(**left.get(i)?)
    }

    /// `this` has a field of that name, or the param is its id.
    fn held(&self, name: &str) -> bool {
        SELF_ID.contains(&name) || self.this().is_some_and(|n| self.key(n, "", name, None).is_ok())
    }

    /// The param's value and where it came from.
    pub fn param<T: Dec>(&mut self, name: &str, need: Need) -> Result<(At, T), String> {
        let at = self.source::<T>(name)?;
        let t = T::dec(self, &at, need)?;
        Ok((at, t))
    }

    fn source<T: Dec>(&self, name: &str) -> Result<At, String> {
        if let Some(v) = self.arg(name).filter(|_| name != "self") {
            return Ok(match (T::STRUCT, self.by_id(v)) {
                (true, Some(node)) => At::Fields { node, prefix: String::new() },
                _ => At::Val { v: v.clone(), node: None },
            });
        }
        if T::STRUCT {
            let node = self.this().ok_or_else(|| format!("unrecorded: {}.this", self.v.f))?;
            return Ok(At::Fields { node, prefix: String::new() });
        }
        if let Some(node) = self.this()
            && let Ok(k) = self.key(node, "", name, None)
        {
            return self.at(node, k);
        }
        if SELF_ID.contains(&name)
            && let Some(id) = self.v.ent
        {
            return Ok(At::Val { v: id.into(), node: None });
        }
        Err(format!("unmapped: param {name} | {}", self.v.f))
    }

    /// The recorded path of field `name` under `prefix`: a key, or the prefix of some.
    fn key(&self, node: usize, prefix: &str, name: &str, alias: Option<&str>) -> Result<String, String> {
        let keys = &self.node(node).ok_or("no node")?.v;
        let find = |want: &str| {
            let mut hits: Vec<String> = keys
                .keys()
                .filter_map(|k| {
                    let rest = if prefix.is_empty() { k.as_str() } else { k.strip_prefix(prefix)?.strip_prefix('.')? };
                    let head = rest.split('.').next().unwrap_or(rest);
                    (plain(head) == want).then(|| if prefix.is_empty() { head.to_owned() } else { format!("{prefix}.{head}") })
                })
                .collect();
            hits.sort();
            hits.dedup();
            hits
        };
        let mut hits = find(&plain(name));
        if hits.is_empty()
            && let Some(a) = alias
        {
            hits = find(&plain(a));
        }
        match hits.as_slice() {
            [k] => Ok(k.clone()),
            [] => Err("no recorded field of that name".into()),
            // a property's value and its backing field agree, or the pair is ambiguous
            [a, rest @ ..] if rest.iter().all(|b| keys.get(a).is_some() && keys.get(a) == keys.get(b)) => Ok(a.clone()),
            _ => Err(format!("ambiguous: {}", hits.join(", "))),
        }
    }

    fn at(&self, node: usize, key: String) -> Result<At, String> {
        let n = self.node(node).ok_or("no node")?;
        Ok(match n.v.get(&key) {
            Some(v) => At::Val { v: v.clone(), node: Some((node, key)) },
            None => At::Fields { node, prefix: key },
        })
    }

    fn sub(&self, at: &At, name: &str, alias: Option<&str>, owner: &str) -> Result<At, String> {
        let gap = |why: String| format!("unmapped: {owner}.{name} | {why}");
        match at {
            At::Fields { node, prefix } => self.key(*node, prefix, name, alias).and_then(|k| self.at(*node, k)).map_err(gap),
            At::Val { v: Value::Object(o), node } => {
                let hit = |want: &str| o.iter().filter(|(k, _)| plain(k) == want).collect::<Vec<_>>();
                let mut hits = hit(&plain(name));
                if hits.is_empty()
                    && let Some(a) = alias
                {
                    hits = hit(&plain(a));
                }
                match hits.as_slice() {
                    [(_, v)] => Ok(At::Val { v: (*v).clone(), node: None }),
                    _ => Err(gap(format!("{} recorded fields of that name{}", hits.len(), if node.is_some() { " in the value" } else { " in the arg" }))),
                }
            }
            At::Val { v, .. } => Err(gap(format!("the recorded value is {}", kind(v)))),
        }
    }

    /// Struct field `name`: its recorded value; a placeholder only when no read reaches it.
    pub fn field<T: Dec>(&self, at: &At, name: &str, alias: Option<&str>, owner: &str, need: Need, unread: Option<fn() -> T>) -> Result<T, String> {
        if let (false, Some(d)) = (need.has(name), unread) {
            return Ok(d());
        }
        // a struct of ours that vanilla keeps flat: its own fields are looked up beside it
        match self.sub(at, name, alias, owner) {
            Ok(a) => T::dec(self, &a, ALL),
            Err(_) if T::STRUCT => T::dec(self, at, ALL),
            Err(e) => Err(e),
        }
    }

    /// A field no decoder covers.
    #[allow(clippy::too_many_arguments)]
    pub fn gap<T>(&self, _: &At, name: &str, _: Option<&str>, _: &str, need: Need, unread: Option<fn() -> T>, why: &str) -> Result<T, String> {
        match (need.has(name), unread) {
            (false, Some(d)) => Ok(d()),
            _ => Err(why.to_owned()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn put_field<T: Dec>(&self, at: &At, name: &str, alias: Option<&str>, owner: &str, need: Need, v: &T, out: &mut Out) -> Result<(), String> {
        if !need.has(name) {
            return Ok(());
        }
        match self.sub(at, name, alias, owner) {
            Ok(a) => v.put(self, &a, ALL, out),
            Err(_) if T::STRUCT => v.put(self, at, ALL, out),
            Err(e) => Err(e),
        }
    }

    /// A `&mut` param after the call.
    pub fn put<T: Dec>(&mut self, at: &At, v: &T, need: Need) -> Result<(), String> {
        let mut out = std::mem::take(&mut self.out);
        let r = v.put(self, at, need, &mut out);
        self.out = out;
        r
    }

    pub fn ret<T: Dec>(&mut self, r: &T) -> Result<(), String> {
        let Some(want) = &self.v.ret else { return Ok(()) };
        let ours = r.value().ok_or_else(|| reason::no_encoder(T::NAME))?;
        // vanilla's own spelling of the same value: a null reference is ours' id 0
        let same = T::dec(self, &At::Val { v: want.clone(), node: None }, ALL).is_ok_and(|w| w.value().as_ref() == Some(&ours));
        self.ret = Some(if same { want.clone() } else { ours });
        Ok(())
    }

    /// The return has no encoder: fine only when vanilla recorded none.
    pub fn no_ret(&self, why: &str) -> Result<(), String> {
        if self.v.ret.is_none() { Ok(()) } else { Err(why.to_owned()) }
    }
}

pub fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a bool",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}
