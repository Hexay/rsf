//! Whether a passing vector can fail: change one recorded output, rerun the port, expect a fail
//! (docs/net/PROBES.md § Vectors). Rerunning, not re-comparing: a port echoing `post` passes every tamper.

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::check::{Outcome, Port, check};
use crate::format::{Node, Vector};

/// The recorded outputs of `v` (a pass) whose change fails it: `ret`, `out` params, changed and kept fields, callees,
/// statics, Random state. Kept fields stop at the first that does.
pub fn witnesses(port: &dyn Port, v: &Vector, probed: &HashSet<String>) -> Vec<String> {
    let fails = |t: &Vector| match check(port, t, probed) {
        // ours held no value there: the fail says nothing of the port
        Outcome::Fail(e) | Outcome::FailUnmodelled(e) => !e.ends_with("not modelled"),
        Outcome::Pass | Outcome::Skip(_) => false,
    };
    let mut out = Vec::new();
    let mut attempt = |name: String, change: &dyn Fn(&mut Vector)| {
        let mut t = v.clone();
        change(&mut t);
        let hit = fails(&t);
        if hit {
            out.push(name);
        }
        hit
    };
    if let Some(r) = &v.ret {
        attempt("ret".into(), &|t| t.ret = Some(bump(r)));
    }
    for (k, x) in &v.out {
        attempt(format!("out {k}"), &|t| {
            t.out.insert(k.clone(), bump(x));
        });
    }
    if !v.partial && !v.calls.is_empty() {
        attempt("calls".into(), &|t| {
            t.calls.pop();
        });
    }
    for (k, x) in &v.post.s {
        attempt(format!("static {k}"), &|t| {
            t.post.s.insert(k.clone(), bump(x));
        });
    }
    if let Some(r) = v.post.rng.or(v.pre.rng) {
        attempt("rng".into(), &|t| t.post.rng = Some([r[0] ^ 1, r[1], r[2], r[3]]));
    }
    let mut kept = Vec::new();
    for pre in &v.pre.nodes {
        let post = v.post.nodes.iter().find(|p| same(p, pre));
        if post.is_some_and(|p| p.destroyed) {
            continue;
        }
        for (k, old) in &pre.v {
            match post.and_then(|p| p.v.get(k)).filter(|x| *x != old) {
                Some(x) => {
                    attempt(format!("{}.{k}", pre.ty), &|t| set_post(t, pre, k, bump(x)));
                }
                None => kept.push((pre, k, old)),
            }
        }
    }
    for (pre, k, old) in kept {
        if attempt(format!("kept {}.{k}", pre.ty), &|t| set_post(t, pre, k, bump(old))) {
            break;
        }
    }
    out
}

fn same(a: &Node, b: &Node) -> bool {
    (a.id, a.host, &a.at) == (b.id, b.host, &b.at)
}

fn set_post(t: &mut Vector, pre: &Node, k: &str, x: Value) {
    let i = t.post.nodes.iter().position(|p| same(p, pre)).unwrap_or_else(|| {
        t.post.nodes.push(Node { v: Map::new(), inv: None, save: None, ..pre.clone() });
        t.post.nodes.len() - 1
    });
    t.post.nodes[i].v.insert(k.to_owned(), x);
}

/// Another value of `x`'s shape (floats travel as their bits, `0x…`).
fn bump(x: &Value) -> Value {
    match x {
        Value::Null => Value::from(1),
        Value::Bool(b) => Value::Bool(!b),
        Value::Number(n) => n.as_i64().map_or_else(|| Value::from(0), |i| Value::from(i ^ 1)),
        Value::String(s) => match s.strip_prefix("0x").and_then(|h| h.chars().last()) {
            Some(c) => Value::from(format!("{}{}", &s[..s.len() - 1], if c == '1' { '2' } else { '1' })),
            None => Value::from(format!("{s}x")),
        },
        Value::Array(a) => Value::Array(match a.split_first() {
            Some((h, rest)) => std::iter::once(bump(h)).chain(rest.iter().cloned()).collect(),
            None => vec![Value::from(1)],
        }),
        Value::Object(o) => Value::Object(match o.iter().next() {
            Some((k, y)) => {
                let mut o = o.clone();
                o.insert(k.clone(), bump(y));
                o
            }
            None => std::iter::once(("x".to_owned(), Value::from(1))).collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Observed;

    /// Writes `x` = 2 and returns true, or copies both from `post`.
    struct P {
        echo: bool,
    }
    impl Port for P {
        fn run(&self, v: &Vector, _: &HashSet<String>) -> Option<Result<Observed, String>> {
            let mut o = Observed { ret: Some(Value::Bool(true)), ..Default::default() };
            let mut f = Map::from_iter([("x".to_owned(), Value::from(2))]);
            if self.echo {
                o.ret.clone_from(&v.ret);
                f.insert("x".into(), v.post.nodes[0].v["x"].clone());
            }
            o.nodes.insert(1, f);
            Some(Ok(o))
        }
    }

    fn vector() -> Vector {
        serde_json::from_value(serde_json::json!({
            "fn": "A.B", "ent": 1, "ret": true, "src": "r1#1", "partial": true,
            "pre": { "nodes": [{ "id": 1, "type": "A", "v": { "x": 1, "y": 2 } }] },
            "post": { "nodes": [{ "id": 1, "type": "A", "v": { "x": 2 } }] },
        }))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn counts_what_ours_computed() {
        assert_eq!(witnesses(&P { echo: false }, &vector(), &HashSet::new()), ["ret", "A.x"]);
    }

    #[test]
    fn an_echo_of_post_has_no_witness() {
        assert!(witnesses(&P { echo: true }, &vector(), &HashSet::new()).is_empty());
    }
}
