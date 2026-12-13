//! Items in a vector (docs/net/PROBES.md § Vectors, items): an `Item` or `ItemContainer` is an id-less
//! node recorded by value, `this` when it is the first node; an arg names one as `{"item": uid}` /
//! `{"container": uid}`; an item's `info` is its ItemDefinition's itemid, and an ItemDefinition arg
//! is `{"itemid": n}`. Also the by-value `this` an invoker leaves after the call ([`put_this`]),
//! which the check compares with vanilla's post (`Observed::this_node`).

use std::cell::RefCell;

use rsf_vectors::format::Node;
use serde_json::{Map, Value};

use super::Cx;

pub const ITEM: &str = "Item";
pub const CONTAINER: &str = "ItemContainer";

/// The by-value nodes of class `ty`, in record order (an index here is the node's handle).
pub fn nodes<'v>(v: &'v rsf_vectors::Vector, ty: &'v str) -> impl Iterator<Item = &'v Node> {
    v.pre.nodes.iter().filter(move |n| n.id.is_none() && n.host.is_none() && n.ty == ty)
}

/// `this` is a by-value `ty` node: it is index 0 of [`nodes`].
pub fn this_is(v: &rsf_vectors::Vector, ty: &str) -> bool {
    v.this().is_some_and(|n| n.id.is_none() && n.host.is_none() && n.ty == ty)
}

/// Which by-value `ty` node a param is: `{key: uid}` names it, null is none, and with no arg of
/// that name it is `this` when `this` is one (once per call, as an `Entity` param takes `this`).
pub fn index(cx: &mut Cx, name: &str, ty: &str, key: &str) -> Result<Option<usize>, String> {
    let a = match cx.v.args.get(name) {
        Some(a) => a,
        None if this_is(cx.v, ty) && cx.claim_this() => return Ok(Some(0)),
        None => cx.renamed(name).ok_or_else(|| format!("arg {name} not recorded"))?,
    };
    if a.is_null() {
        return Ok(None);
    }
    let uid = a.get(key).and_then(Value::as_u64).ok_or_else(|| format!("arg {name}: not a {ty} ({{\"{key}\": uid}})"))?;
    nodes(cx.v, ty).position(|n| n.v.get("uid").and_then(Value::as_u64) == Some(uid)).map(Some).ok_or_else(|| format!("arg {name}: {ty} {uid} not recorded"))
}

/// An `{"itemid": n}` arg.
pub fn itemid_arg(cx: &Cx, name: &str) -> Result<i32, String> {
    let a = cx.arg(name)?;
    a.get("itemid").and_then(Value::as_i64).and_then(|i| i32::try_from(i).ok()).ok_or_else(|| format!("arg {name}: not an ItemDefinition ({{\"itemid\": n}})"))
}

/// An item node's ItemDefinition, when recorded.
pub fn info(n: &Node) -> Option<i32> {
    n.v.get("info").and_then(Value::as_i64).and_then(|i| i32::try_from(i).ok())
}

/// The item nodes recorded without their definition: the call runs without it (`Observed::unmodelled`).
pub fn unrecorded(v: &rsf_vectors::Vector) -> Vec<String> {
    nodes(v, ITEM).filter(|n| info(n).is_none()).map(|_| format!("pre {ITEM}.info: not recorded")).take(1).collect()
}

thread_local! {
    static THIS_OUT: RefCell<Option<Map<String, Value>>> = const { RefCell::new(None) };
}

/// The by-value `this`'s fields after the call (vanilla names and encodings).
pub fn put_this(fields: Map<String, Value>) {
    THIS_OUT.with(|t| *t.borrow_mut() = Some(fields));
}

pub fn take_this() -> Option<Map<String, Value>> {
    THIS_OUT.with(|t| t.borrow_mut().take())
}
