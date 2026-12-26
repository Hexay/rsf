//! Decoding a vector's `args` into a port's parameters (the inverse of `probe::ProbeArg`), for the
//! invokers `#[hit]`/`#[port]` generate. A parameter type with no [`FromProbe`] still compiles
//! (the `Dec` autoref fallback) and skips the vector at run time with `no-decoder: <type>`.

use std::marker::PhantomData;

use bevy_ecs::prelude::{Entity, World};
use rsf_vectors::format::f32_of;
use rsf_vectors::reason;
use serde_json::Value;

use crate::entity::{NetId, NetIndex};
use crate::probe::V;

/// One vector's call: its args, and whether `this` (`ent`) has gone to an `Entity` parameter.
pub struct Cx<'a> {
    pub world: &'a World,
    pub v: &'a rsf_vectors::Vector,
    this_used: bool,
    names: Option<super::arg_names::Names>,
    /// The fields of a by-value `this` the method reaches, when known (`by_value`).
    pub reads: Option<&'static [&'static str]>,
}

impl<'a> Cx<'a> {
    pub fn new(world: &'a World, v: &'a rsf_vectors::Vector) -> Self {
        Self { world, v, this_used: false, names: None, reads: None }
    }

    /// A generated invoker's: port `tag`'s params are `ours`, matched to vanilla's (`arg_names`).
    pub fn named(mut self, tag: &str, ours: &[&str]) -> Self {
        self.names = super::arg_names::Names::new(tag, ours, &self.v.args);
        self
    }

    /// A recorded arg, else a field of a component or by-value `this` (ports pass those as params:
    /// `HelicopterTurret.left`), else vanilla's arg ours' `name` stands for, else null for a param
    /// vanilla has no arg for (an `Option` decodes None; most types still skip).
    pub fn arg(&self, name: &str) -> Result<&'a Value, String> {
        static NULL: Value = Value::Null;
        let this = self.this_node().map(|n| &n.v);
        (self.v.args.get(name).or_else(|| this.and_then(|t| t.get(name))))
            .or_else(|| self.renamed(name))
            .or_else(|| self.names.as_ref().is_some_and(|n| n.ours_only(name)).then_some(&NULL))
            .ok_or_else(|| format!("arg {name} not recorded"))
    }

    /// Vanilla's arg for ours' `name` when vanilla calls it something else.
    pub(super) fn renamed(&self, name: &str) -> Option<&'a Value> {
        self.v.args.get(self.names.as_ref()?.alias(name)?)
    }

    /// `this` when it has no net id: a component (host + `at`) or a plain class by value.
    pub fn this_node(&self) -> Option<&'a rsf_vectors::format::Node> {
        self.v.this().filter(|n| n.id.is_none())
    }

    /// The member path from the host entity to a component `this` (`myAI.leftGun`).
    pub fn this_at(&self) -> Result<&'a str, String> {
        self.this_node().and_then(|n| n.at.as_deref()).ok_or_else(|| "this: not a located component".into())
    }

    /// The entity vanilla's `this` is, or hangs under (`ent`).
    pub fn host(&self) -> Result<Entity, String> {
        super::part::host(self.world, self.v)
    }

    pub(super) fn entity(&self, id: u64) -> Result<Entity, String> {
        self.world.resource::<NetIndex>().0.get(&NetId(id)).copied().ok_or_else(|| format!("net id {id} not built"))
    }

    /// The sender of a recorded `RPCMessage` arg (`{player, read}`), when the call had one.
    pub(super) fn rpc_player(&self) -> Option<Option<u64>> {
        self.v.args.values().find_map(|a| a.as_object().filter(|o| o.contains_key("read")).map(|o| o.get("player").and_then(Value::as_u64)))
    }

    /// An `Entity` parameter: the recorded arg of that name, a `player` param the RPC's sender,
    /// else vanilla's `this` once.
    fn ent_param(&mut self, name: &str) -> Result<Option<Entity>, String> {
        let this_free = !self.this_used && self.v.ent.is_some();
        let recorded = self.v.args.get(name).or_else(|| if this_free { None } else { self.renamed(name) });
        if let Some(a) = recorded {
            return match a {
                Value::Null => Ok(None),
                a => a.as_u64().ok_or_else(|| format!("arg {name}: not a net id")).and_then(|id| self.entity(id)).map(Some),
            };
        }
        if name == "player"
            && let Some(id) = self.rpc_player()
        {
            return id.map(|id| self.entity(id)).transpose();
        }
        if !self.claim_this() {
            return Err(format!("arg {name} not recorded"));
        }
        let id = self.v.ent.ok_or("no this")?;
        self.entity(id).map(Some)
    }

    /// Vanilla's `this` goes to the first parameter that asks (an `Entity`, an item ref); false after.
    pub(super) fn claim_this(&mut self) -> bool {
        !std::mem::replace(&mut self.this_used, true)
    }
}

pub trait FromProbe: Sized {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String>;
}

/// A plain value as the probe encodes it.
pub trait FromValue: Sized {
    fn from_value(v: &Value) -> Option<Self>;
}

impl<T: FromValue> FromProbe for T {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let a = cx.arg(name)?;
        T::from_value(a).ok_or_else(|| format!("arg {name}: can't decode {a}"))
    }
}

impl FromProbe for Entity {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        cx.ent_param(name)?.ok_or_else(|| format!("arg {name}: null"))
    }
}

/// An RPC's unread payload (`RPCMessage.read`): a port reading its body takes this, named
/// `rpc` as vanilla's parameter; its sender is the `player` param.
#[derive(Debug, Clone, Default)]
pub struct RpcRead(pub Vec<u8>);

impl FromProbe for RpcRead {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        use base64::Engine as _;
        let b64 = cx.arg(name)?.get("read").and_then(Value::as_str).ok_or_else(|| format!("arg {name}: no read"))?;
        base64::engine::general_purpose::STANDARD.decode(b64).map(RpcRead).map_err(|e| format!("arg {name}: {e}"))
    }
}

impl FromProbe for Option<Entity> {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        cx.ent_param(name)
    }
}

impl FromValue for f32 {
    fn from_value(v: &Value) -> Option<Self> {
        f32_of(v).or_else(|| v.as_f64().map(|f| f as f32))
    }
}

impl FromValue for f64 {
    fn from_value(v: &Value) -> Option<Self> {
        let s = v.as_str()?.strip_prefix("0x")?;
        u64::from_str_radix(s, 16).ok().map(f64::from_bits)
    }
}

impl FromValue for bool {
    fn from_value(v: &Value) -> Option<Self> {
        v.as_bool()
    }
}

impl FromValue for String {
    fn from_value(v: &Value) -> Option<Self> {
        v.as_str().map(str::to_owned)
    }
}

// An ItemDefinition arg (`{"itemid": n}`) is its itemid, an Item (`{"item": uid}`) its uid.
macro_rules! ints {
    ($($t:ty),*) => {$(
        impl FromValue for $t {
            fn from_value(v: &Value) -> Option<Self> {
                let v = v.get("itemid").unwrap_or(v);
                v.as_i64().and_then(|i| <$t>::try_from(i).ok()).or_else(|| v.as_u64().and_then(|u| <$t>::try_from(u).ok()))
            }
        }
    )*};
}

ints!(i8, i16, i32, i64, u8, u16, u32);

/// A net id or user id; null is 0: a C# value type is never null, so a null arg was a reference
/// (`BasePlayer sourcePlayer`) that ours carries as its id.
impl FromValue for u64 {
    fn from_value(v: &Value) -> Option<Self> {
        let v = v.get("item").unwrap_or(v);
        if v.is_null() { Some(0) } else { v.as_u64().or_else(|| v.as_i64().and_then(|i| u64::try_from(i).ok())) }
    }
}

impl FromValue for Vec<i32> {
    fn from_value(v: &Value) -> Option<Self> {
        v.as_array()?.iter().map(i32::from_value).collect()
    }
}

impl FromValue for NetId {
    fn from_value(v: &Value) -> Option<Self> {
        v.as_u64().map(NetId)
    }
}

/// The positions of the vector's path nodes (`{pos}` args, AStarNode `{g,h,pos,parent}` args and
/// by-value `this` fields), first seen first. A path-node param is an index into these, and a
/// static fn's path is rebuilt from them (docs/net/PROBES.md § Vectors, path nodes).
pub fn path_nodes(v: &rsf_vectors::Vector) -> Vec<rsf_physics::Vec3> {
    let this = v.this().filter(|n| n.id.is_none()).into_iter().flat_map(|n| n.v.values());
    let mut out = Vec::new();
    for p in v.args.values().chain(this).filter_map(Value::as_object).flat_map(|o| [o.get("pos"), o.get("parent")]) {
        if let Some(p) = p.and_then(rsf_physics::Vec3::from_value)
            && !out.contains(&p)
        {
            out.push(p);
        }
    }
    out
}

/// A count or index; a path-node arg (`{pos}`) is its index in [`path_nodes`].
impl FromProbe for usize {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        let a = cx.arg(name)?;
        let Some(pos) = a.get("pos") else {
            return a.as_u64().and_then(|u| usize::try_from(u).ok()).ok_or_else(|| format!("arg {name}: can't decode {a}"));
        };
        let p = rsf_physics::Vec3::from_value(pos).ok_or_else(|| format!("arg {name}: no node position {pos}"))?;
        path_nodes(cx.v).iter().position(|&n| n == p).ok_or_else(|| format!("arg {name}: {pos} not a path node"))
    }
}

impl FromProbe for Option<usize> {
    fn from_probe(cx: &mut Cx, name: &str) -> Result<Self, String> {
        if cx.arg(name)?.is_null() { Ok(None) } else { usize::from_probe(cx, name).map(Some) }
    }
}

pub(super) fn floats<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array().filter(|a| a.len() == N)?;
    let mut out = [0.0; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = f32_of(x)?;
    }
    Some(out)
}

impl FromValue for crate::math::Vec3 {
    fn from_value(v: &Value) -> Option<Self> {
        floats::<3>(v).map(|[x, y, z]| Self::new(x, y, z))
    }
}

impl FromValue for rsf_physics::Vec3 {
    fn from_value(v: &Value) -> Option<Self> {
        floats::<3>(v).map(|[x, y, z]| rsf_physics::v3(x, y, z))
    }
}

impl FromValue for rsf_physics::Quat {
    fn from_value(v: &Value) -> Option<Self> {
        floats::<4>(v).map(|[x, y, z, w]| rsf_physics::quat(x, y, z, w))
    }
}

impl FromValue for [f32; 2] {
    fn from_value(v: &Value) -> Option<Self> {
        floats::<2>(v)
    }
}

impl<T: FromValue> FromValue for Option<T> {
    fn from_value(v: &Value) -> Option<Self> {
        if v.is_null() { Some(None) } else { T::from_value(v).map(Some) }
    }
}

/// Autoref dispatch: `(&Dec::<T>::new()).dec(cx, name)` decodes when `T: FromProbe`, else skips.
pub struct Dec<T>(PhantomData<T>);

impl<T> Dec<T> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

pub trait DecArg {
    type Out;
    fn dec(&self, cx: &mut Cx, name: &str) -> Result<Self::Out, String>;
}

impl<T: FromProbe> DecArg for Dec<T> {
    type Out = T;
    fn dec(&self, cx: &mut Cx, name: &str) -> Result<T, String> {
        T::from_probe(cx, name)
    }
}

pub trait DecSkip {
    type Out;
    fn dec(&self, cx: &mut Cx, name: &str) -> Result<Self::Out, String>;
}

impl<T> DecSkip for &Dec<T> {
    type Out = T;
    fn dec(&self, _: &mut Cx, name: &str) -> Result<T, String> {
        Err(reason::detail(reason::no_decoder(std::any::type_name::<T>()), format!("param {name}")))
    }
}

/// A return value as vanilla records it (an entity as its net id).
pub fn ret_json(world: &World, v: Option<V>) -> Option<Value> {
    v.map(|v| match v {
        V::Ent(e) => V::ent(world, e).json(),
        v => v.json(),
    })
}
