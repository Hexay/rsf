//! Saved nodes (`save = true` probes): ours' disk `Save()` of a node after the call against
//! vanilla's, leaf by leaf through [`crate::proto`]. Vanilla's post save is the pre one when the
//! call left it alone (extract keeps only changed saves), so "every leaf vanilla changed equals,
//! every leaf it kept is still pre's" is one equality against that.

use base64::Engine as _;

use crate::format::Node;
use crate::proto::{ENTITY, Leaves, Schema, ulps};

/// Differing leaves a failure lists.
const SHOWN: usize = 6;

pub fn decode(schema: &Schema, b64: &str) -> Result<Leaves, String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| format!("save base64: {e}"))?;
    schema.leaves(ENTITY, &bytes)
}

/// The first leaf (path order) where ours differs from vanilla's post save, `ignored` aside.
pub fn compare(schema: &Schema, pre: &Node, post: Option<&Node>, ours: &[u8], ignored: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let Some(want) = post.and_then(|p| p.save.as_deref()).or(pre.save.as_deref()) else { return Ok(()) };
    let id = pre.id.map(|i| i.to_string()).unwrap_or_else(|| "this".into());
    compare_leaves(schema, &format!("{}#{id}", pre.ty), want, ours, ignored)
}

/// The first leaf (path order) where `ours` differs from vanilla's base64 `want`, `ignored` aside;
/// the error starts with `label`.
pub fn compare_leaves(schema: &Schema, label: &str, want: &str, ours: &[u8], ignored: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let want = decode(schema, want)?;
    let got = schema.leaves(ENTITY, ours)?;
    let keys = want.keys().chain(got.keys().filter(|k| !want.contains_key(*k)));
    let mut keys: Vec<&String> = keys.filter(|k| want.get(*k) != got.get(*k) && !ignored(k)).collect();
    keys.sort();
    if keys.is_empty() {
        return Ok(());
    }
    let show = |v: Option<&crate::proto::Val>| v.map_or("<missing>".into(), |v| v.show());
    let leaf = |k: &String| {
        let (w, g) = (want.get(k), got.get(k));
        let u = match (w, g) {
            (Some(a), Some(b)) => ulps(a, b).map(|u| format!(" ({u} ulps)")).unwrap_or_default(),
            _ => String::new(),
        };
        format!("{k}: vanilla {} ours {}{u}", show(w), show(g))
    };
    let shown: Vec<String> = keys.iter().take(SHOWN).map(|k| leaf(k)).collect();
    let more = if keys.len() > SHOWN { format!("; +{} more leaves", keys.len() - SHOWN) } else { String::new() };
    Err(format!("{label} {}{more}", shown.join("; ")))
}
