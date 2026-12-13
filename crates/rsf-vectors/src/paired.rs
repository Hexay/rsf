//! How many of a passing vector's compared values prove something (docs/oracle/BATCH.md § Proof): values
//! vanilla changed that ours reported equal. A no-op port matches what vanilla kept, so kept values,
//! ignored fields and a default `ret` don't count; a pass pairing none is no proof.

use serde_json::{Map, Value};

use crate::check::{Observed, Port};
use crate::format::{Node, Vector};

/// What vanilla's record shows the call did that a port run without a world ([`Observed::unobserved`]) can't.
/// Any callee counts: the record doesn't say which of them only read.
pub fn unseen(v: &Vector) -> Option<&'static str> {
    let changed = |f: fn(&Node, &Node) -> bool| v.pre.nodes.iter().filter_map(|n| Some((n, v.post.node(n.id?)?))).any(|(a, b)| f(a, b));
    if !v.calls.is_empty() || v.partial {
        Some("callees")
    } else if v.post.rng.is_some() && v.post.rng != v.pre.rng {
        Some("random draws")
    } else if v.post.nodes.iter().any(|n| n.destroyed) {
        Some("a kill")
    } else if v.msg.is_some() || changed(|a, b| b.save.is_some() && a.save != b.save) {
        Some("a save change")
    } else if changed(|a, b| b.inv.is_some() && a.inv != b.inv) {
        Some("an invoke change")
    } else if v.post.s.iter().any(|(k, x)| v.pre.s.get(k) != Some(x)) {
        Some("a static write")
    } else {
        None
    }
}

/// Values of `v`'s post that differ from its pre and that `obs` reported (call after a pass).
pub fn count(port: &dyn Port, v: &Vector, obs: &Observed) -> usize {
    if obs.unobserved && unseen(v).is_some() {
        return 0;
    }
    let mut n = 0;
    // the id-less node as check::compare picks it
    if let (Some(ours), Some(pre)) = (&obs.this_node, v.pre.nodes.iter().find(|n| n.id.is_none())) {
        let post = v.post.nodes.iter().find(|p| p.id.is_none() && !p.destroyed);
        n += fields(port, &pre.ty, &pre.v, post.map(|p| &p.v), ours);
    }
    for pre in &v.pre.nodes {
        if let Some((host, at)) = pre.part()
            && let Some(ours) = obs.parts.get(&(host, at.to_owned()))
        {
            n += fields(port, &pre.ty, &pre.v, v.post.part(host, at).map(|p| &p.v), ours);
        }
        let Some(id) = pre.id else { continue };
        let post = v.post.node(id);
        if post.is_some_and(|p| p.destroyed) {
            n += 1;
            continue;
        }
        if let Some(ours) = obs.nodes.get(&id) {
            n += fields(port, &pre.ty, &pre.v, post.map(|p| &p.v), ours);
        }
        let post_inv = post.and_then(|p| p.inv.as_ref());
        if obs.inv.contains_key(&id) && post_inv.is_some_and(|i| Some(i) != pre.inv.as_ref()) {
            n += 1;
        }
        if obs.saves.contains_key(&id) && post.and_then(|p| p.save.as_ref()).is_some_and(|s| Some(s) != pre.save.as_ref()) {
            n += 1;
        }
    }
    n += usize::from(v.msg.is_some() && obs.msg.is_some());
    n += obs.statics.keys().filter(|k| v.post.s.get(*k).is_some_and(|x| v.pre.s.get(*k) != Some(x))).count();
    n += usize::from(obs.rng.is_some() && v.post.rng.is_some() && v.post.rng != v.pre.rng);
    n += usize::from(v.ret.as_ref().is_some_and(|r| !default(r)));
    if !v.partial {
        n += v.calls.len();
    }
    n
}

/// Changed fields (post values unlike pre) ours reported and the port doesn't ignore.
fn fields(port: &dyn Port, ty: &str, pre: &Map<String, Value>, post: Option<&Map<String, Value>>, ours: &Map<String, Value>) -> usize {
    post.into_iter().flatten().filter(|(k, x)| pre.get(*k) != Some(*x) && ours.contains_key(*k) && !port.ignored(ty, k)).count()
}

/// What a stub returning `default(T)` would also return: false, 0, +0.0 bits, null, empty.
pub fn default(r: &Value) -> bool {
    match r {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => s.is_empty() || s.strip_prefix("0x").is_some_and(|h| h.bytes().all(|b| b == b'0')),
        Value::Array(a) => a.iter().all(default),
        Value::Object(o) => o.values().all(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::check_paired;
    use std::collections::HashSet;

    struct Echo(Observed);
    impl Port for Echo {
        fn run(&self, _: &Vector, _: &HashSet<String>) -> Option<Result<Observed, String>> {
            Some(Ok(Observed { nodes: self.0.nodes.clone(), ret: self.0.ret.clone(), ..Observed::default() }))
        }
    }

    fn vector(ret: Value, post: Value) -> Vector {
        serde_json::from_value(serde_json::json!({
            "fn": "A.B", "ent": 1, "ret": ret, "src": "r1#1", "partial": true,
            "pre": { "nodes": [{ "id": 1, "type": "A", "v": { "x": 1, "y": 2 } }] },
            "post": { "nodes": post },
        }))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    fn ours(x: i64, ret: Value) -> Echo {
        let mut o = Observed { ret: Some(ret), ..Observed::default() };
        o.nodes.insert(1, serde_json::from_value(serde_json::json!({ "x": x, "y": 2 })).unwrap_or_else(|e| panic!("{e}")));
        Echo(o)
    }

    #[test]
    fn a_noop_pass_pairs_nothing() {
        let v = vector(Value::Bool(false), serde_json::json!([]));
        let (o, n) = check_paired(&ours(1, Value::Bool(false)), &v, &HashSet::new());
        assert_eq!((o, n), (crate::check::Outcome::Pass, 0), "kept fields and a default ret prove nothing");
    }

    #[test]
    fn changed_fields_and_a_real_ret_pair() {
        let v = vector(Value::from(7), serde_json::json!([{ "id": 1, "type": "A", "v": { "x": 5 } }]));
        let (o, n) = check_paired(&ours(5, Value::from(7)), &v, &HashSet::new());
        assert_eq!((o, n), (crate::check::Outcome::Pass, 2));
    }

    #[test]
    fn a_pass_with_an_effect_it_cant_see_proves_nothing() {
        let mut v = vector(Value::from(7), serde_json::json!([]));
        let alone = Observed { ret: Some(Value::from(7)), unobserved: true, ..Observed::default() };
        let port = ours(1, Value::Null);
        v.partial = false;
        assert_eq!((unseen(&v), count(&port, &v, &alone)), (None, 1));
        v.calls = vec![serde_json::from_value(serde_json::json!({ "fn": "A.C", "ent": 1 })).unwrap_or_else(|e| panic!("{e}"))];
        assert_eq!((unseen(&v), count(&port, &v, &alone)), (Some("callees"), 0));
        assert_eq!(count(&port, &v, &Observed { unobserved: false, ..alone }), 2);
    }

    #[test]
    fn defaults() {
        assert!(default(&Value::from("0x00000000")) && default(&serde_json::json!(["0x00000000", 0])));
        assert!(!default(&Value::from("0x80000000")) && !default(&Value::from(true)));
    }
}
