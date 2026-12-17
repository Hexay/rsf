//! How many of a passing vector's compared values prove something (docs/oracle/BATCH.md § Proof): values
//! vanilla changed that ours reported equal. A no-op port matches what vanilla kept, so kept values,
//! ignored fields and a default `ret` don't count; a pass pairing none is no proof.

use serde_json::{Map, Value};

use crate::check::{Observed, Port};
use crate::evidence::{self, Save};
use crate::format::{Node, Vector};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Proof {
    /// Values of `v`'s post that differ from its pre and that `obs` reported, a save only when the fn wrote it;
    /// 0 for a value-returning fn's vector without its return ([`evidence`]) or with an [`unseen`] effect.
    pub paired: usize,
    /// The same before 2026-12-13's rules: any save change, any vector.
    pub paired_old: usize,
    /// Nothing but a save change `data/vectors/save-writes.tsv` doesn't cover.
    pub save_unlisted: bool,
    /// [`evidence::lacks_return`].
    pub no_return: bool,
    /// Only a constant fn's return pairs ([`evidence::constant_proven`]).
    pub constant: bool,
    /// [`unseen`], when the port ran without a world.
    pub unseen: Option<&'static str>,
}

/// What vanilla's record shows the call did that a port run without a world ([`Observed::unobserved`]) can't.
/// Any callee counts: the record doesn't say which of them only read.
pub fn unseen(v: &Vector) -> Option<&'static str> {
    let changed = |f: fn(&Node, &Node) -> bool| v.pre.nodes.iter().filter_map(|n| Some((n, v.post.node(n.id?)?))).any(|(a, b)| f(a, b));
    if !v.calls.is_empty() || v.partial {
        Some("callees")
    } else if v.post.rng.is_some() && v.post.rng != v.pre.rng {
        Some("random draws")
    } else if v.post.nodes.iter().any(|n| n.destroyed && !n.id.and_then(|i| v.pre.node(i)).is_some_and(|p| p.destroyed)) {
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

/// Call after a pass.
pub fn count(port: &dyn Port, v: &Vector, obs: &Observed) -> Proof {
    let (mut n, mut saves, mut written, mut unlisted) = (0, 0, 0, false);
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
            n += usize::from(!pre.destroyed);
            continue;
        }
        if let Some(ours) = obs.nodes.get(&id) {
            n += fields(port, &pre.ty, &pre.v, post.map(|p| &p.v), ours);
        }
        let post_inv = post.and_then(|p| p.inv.as_ref());
        if obs.inv.contains_key(&id) && post_inv.is_some_and(|i| Some(i) != pre.inv.as_ref()) {
            n += 1;
        }
        if let Some(p) = post
            && obs.saves.contains_key(&id)
            && p.save.is_some()
            && p.save != pre.save
        {
            saves += 1;
            match evidence::save(port, &v.f, pre, p) {
                Save::Written => written += 1,
                Save::Unlisted => unlisted = true,
                Save::Drift => {}
            }
        }
    }
    n += usize::from(v.msg.is_some() && obs.msg.is_some());
    n += obs.statics.keys().filter(|k| v.post.s.get(*k).is_some_and(|x| v.pre.s.get(*k) != Some(x))).count();
    n += usize::from(obs.rng.is_some() && v.post.rng.is_some() && v.post.rng != v.pre.rng);
    if !v.partial {
        n += crate::check::compared(port, &v.f, &v.calls).len();
    }
    let told = usize::from(v.ret.as_ref().is_some_and(|r| !default(r)));
    let old = n + told + saves;
    let is_constant = evidence::is_constant(&v.f);
    let proven = is_constant && evidence::constant_proven(port, v, obs);
    let constant = proven && n + written == 0;
    n += if is_constant { usize::from(proven) } else { told };
    let no_return = evidence::lacks_return(v, obs);
    let unseen = unseen(v).filter(|_| obs.unobserved);
    let barred = no_return || unseen.is_some();
    let paired = if barred || evidence::untrusted(v) { 0 } else { n + written };
    Proof { paired, paired_old: old, save_unlisted: unlisted && n + written == 0, no_return, constant: constant && !barred, unseen }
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
        let (o, p) = check_paired(&ours(1, Value::Bool(false)), &v, &HashSet::new());
        assert_eq!((o, p.paired), (crate::check::Outcome::Pass, 0), "kept fields and a default ret prove nothing");
    }

    #[test]
    fn changed_fields_and_a_real_ret_pair() {
        let v = vector(Value::from(7), serde_json::json!([{ "id": 1, "type": "A", "v": { "x": 5 } }]));
        let (o, p) = check_paired(&ours(5, Value::from(7)), &v, &HashSet::new());
        assert_eq!((o, p.paired), (crate::check::Outcome::Pass, 2));
    }

    #[test]
    fn a_node_dead_before_the_call_is_no_kill() {
        let mut v = vector(Value::Null, serde_json::json!([{ "id": 1, "type": "A", "v": {}, "destroyed": true }]));
        let ours = Observed { destroyed: [1].into(), ..Observed::default() };
        let port = Echo(Observed::default());
        v.partial = false;
        assert_eq!((unseen(&v), count(&port, &v, &ours).paired), (Some("a kill"), 1));
        v.pre.nodes[0].destroyed = true;
        assert_eq!((unseen(&v), count(&port, &v, &ours).paired), (None, 0));
    }

    #[test]
    fn a_return_never_recorded_proves_nothing() {
        let mut v = vector(Value::from(7), serde_json::json!([{ "id": 1, "type": "A", "v": { "x": 5 } }]));
        v.ret = None;
        let (o, p) = check_paired(&ours(5, Value::from(7)), &v, &HashSet::new());
        assert_eq!((o, p.paired, p.paired_old), (crate::check::Outcome::Pass, 0, 1));
        let void = Echo(Observed { ret: None, ..ours(5, Value::Null).0 });
        assert_eq!(check_paired(&void, &v, &HashSet::new()).1.paired, 1, "a void fn has none to record");
    }

    #[test]
    fn a_constant_fns_default_return_proves_it_when_ours_is_watched_for_writes() {
        let mut v = vector(Value::Bool(false), serde_json::json!([]));
        v.f = "BaseEntity.HasSlot".into();
        let p = check_paired(&ours(1, Value::Bool(false)), &v, &HashSet::new()).1;
        assert_eq!((p.paired, p.paired_old, p.constant), (1, 0, true));
        let (o, _) = check_paired(&ours(9, Value::Bool(false)), &v, &HashSet::new());
        assert!(matches!(o, crate::check::Outcome::Fail(_)), "a write vanilla didn't make");
        let blind = Echo(Observed { ret: Some(Value::Bool(false)), ..Observed::default() });
        assert_eq!(check_paired(&blind, &v, &HashSet::new()).1.paired, 0, "ours didn't report this");
        let empty = Echo(Observed { nodes: [(1, Map::new())].into(), ret: Some(Value::Bool(false)), ..Observed::default() });
        assert_eq!(check_paired(&empty, &v, &HashSet::new()).1.paired, 0, "nor any field of it");
        v.oracle = true;
        assert_eq!(check_paired(&ours(1, Value::Bool(false)), &v, &HashSet::new()).1.paired, 1, "an oracle vector's fields are compared");
        v.ret = None;
        assert_eq!(check_paired(&ours(1, Value::Bool(false)), &v, &HashSet::new()).1.paired, 0, "no return recorded");
    }

    #[test]
    fn an_oracle_vectors_idless_this_proves_no_constant() {
        let mut v = vector(Value::Bool(false), serde_json::json!([]));
        v.f = "BaseEntity.HasSlot".into();
        v.pre.nodes[0].id = None;
        let wrote = |x: i64| {
            let this = serde_json::from_value(serde_json::json!({ "x": x })).unwrap_or_else(|e| panic!("{e}"));
            Whole(Observed { this_node: Some(this), ret: Some(Value::Bool(false)), ..Observed::default() })
        };
        assert_eq!(check_paired(&wrote(1), &v, &HashSet::new()).1.paired, 1);
        assert!(matches!(check_paired(&wrote(9), &v, &HashSet::new()).0, crate::check::Outcome::Fail(_)));
        v.oracle = true;
        let (o, p) = check_paired(&wrote(9), &v, &HashSet::new());
        assert_eq!((o, p.paired), (crate::check::Outcome::Pass, 0), "the extra write isn't compared, so nothing is proven");
        let real = |x: i64| Whole(Observed { ret: Some(Value::from(7)), ..wrote(x).0 });
        v.ret = Some(Value::from(7));
        let paired = |p: Whole| check_paired(&p, &v, &HashSet::new()).1.paired;
        assert_eq!((paired(real(1)), paired(real(9))), (1, 0), "a real return counts unless ours wrote to this");
        assert_eq!(paired(Whole(Observed { this_node: None, ..real(1).0 })), 1, "ours has no this");
    }

    struct Whole(Observed);
    impl Port for Whole {
        fn run(&self, _: &Vector, _: &HashSet<String>) -> Option<Result<Observed, String>> {
            Some(Ok(Observed { this_node: self.0.this_node.clone(), ret: self.0.ret.clone(), ..Observed::default() }))
        }
    }

    #[test]
    fn a_constant_null_counts_only_as_a_recorded_and_reported_null() {
        let line = r#"{"fn":"BaseVehicle.VehicleParent","ent":1,"ret":null,"src":"r#1","pre":{"nodes":[{"id":1,"type":"A","v":{"x":1}}]},"post":{}}"#;
        let v = crate::format::parse(line, std::path::Path::new("")).unwrap_or_else(|e| panic!("{e}"));
        assert!(v.null_ret);
        assert_eq!(check_paired(&ours(1, Value::Null), &v, &HashSet::new()).1.paired, 1);
        let silent = Echo(Observed { ret: None, ..ours(1, Value::Null).0 });
        assert_eq!(check_paired(&silent, &v, &HashSet::new()).1.paired, 0);
        let absent = crate::format::parse(&line.replace(r#""ret":null,"#, ""), std::path::Path::new("")).unwrap_or_else(|e| panic!("{e}"));
        assert!(!absent.null_ret);
    }

    #[test]
    fn a_pass_with_an_effect_it_cant_see_proves_nothing() {
        let mut v = vector(Value::from(7), serde_json::json!([]));
        let alone = Observed { ret: Some(Value::from(7)), unobserved: true, ..Observed::default() };
        let port = ours(1, Value::Null);
        v.partial = false;
        assert_eq!((unseen(&v), count(&port, &v, &alone).paired), (None, 1));
        v.calls = vec![serde_json::from_value(serde_json::json!({ "fn": "A.C", "ent": 1 })).unwrap_or_else(|e| panic!("{e}"))];
        let p = count(&port, &v, &alone);
        assert_eq!((p.unseen, p.paired, p.paired_old), (Some("callees"), 0, 2));
        let p = count(&port, &v, &Observed { unobserved: false, ..alone });
        assert_eq!((p.unseen, p.paired), (None, 2));
    }

    #[test]
    fn defaults() {
        assert!(default(&Value::from("0x00000000")) && default(&serde_json::json!(["0x00000000", 0])));
        assert!(!default(&Value::from("0x80000000")) && !default(&Value::from(true)));
    }
}
