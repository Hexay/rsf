//! Edits that change what *unchanged* code does, which comparing items one by one can't see: each is refused.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use syn::{Attribute, ImplItem,Item, ItemImpl, Signature, UseTree};

use super::ast::{self, attrs, bare, has_attr, header, key, mentions, toks};
use crate::modmap::gated;

/// Attributes that leave a fn's callers, and what it registers, as they were.
const QUIET: [&str; 6] = ["doc", "inline", "allow", "expect", "must_use", "cold"];

pub fn find(old: &[Item], new: &[Item]) -> Vec<String> {
    let mut out = Vec::new();
    let live = |i: &&Item| gated(attrs(i)).is_none();
    let prev: HashMap<_, _> = old.iter().filter(live).filter_map(|i| Some((key(i)?, i))).collect();
    for i in new.iter().filter(live) {
        match i {
            Item::Fn(f) => {
                if let Some(Item::Fn(o)) = key(i).and_then(|k| prev.get(&k)).copied() {
                    // a free fn's new registration comes with the overlay's copy
                    let mut f = f.clone();
                    if !registers(&o.attrs) {
                        f.attrs.retain(|a| !registers(std::slice::from_ref(a)));
                    }
                    out.extend(callee((&o.attrs, &o.sig, &bare(&Item::Fn(o.clone()))), (&f.attrs, &f.sig, &bare(i))));
                }
            }
            Item::Mod(m) => {
                let was = old.iter().find_map(|o| if let Item::Mod(o) = o { (o.ident == m.ident).then_some(o) } else { None });
                let Some(was) = was else { continue };
                if loud(&was.attrs) != loud(&m.attrs) {
                    out.push(format!("attributes of mod {} changed", m.ident));
                }
                if let (Some((_, a)), Some((_, b))) = (&was.content, &m.content) {
                    out.extend(find(a, b));
                }
            }
            _ => {}
        }
    }
    impls(old, new, &mut out);
    imports(old, new, &mut out);
    out
}

/// Every name in rsf-port's source: what `#[hit]` may expand to. It is beside `new`, but for an artifact's copy
/// of the source (FASTLOOP_PORT, tools/fastloop/compare.sh).
pub fn port_words(new: &Path) -> Result<BTreeSet<String>, String> {
    let dir = std::env::var_os("FASTLOOP_PORT").map_or_else(|| new.join("../../rsf-port/src"), Into::into);
    let mut files = Vec::new();
    crate::walk(&dir, &mut files);
    if files.is_empty() {
        return Err(format!("{}: no rsf-port source", dir.display()));
    }
    let mut out = BTreeSet::new();
    for p in files {
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let code = t.lines().filter(|l| !l.trim_start().starts_with("//"));
        out.extend(code.flat_map(|l| l.split(|c: char| !(c.is_alphanumeric() || c == '_')).map(str::to_owned)));
    }
    Ok(out)
}

type Callee<'a> = (&'a [Attribute], &'a Signature, &'a str);

fn callee((oa, os, ob): Callee, (na, ns, nb): Callee) -> Option<String> {
    let id = &ns.ident;
    if toks(os) != toks(ns) {
        // an unchanged caller may still compile (a return value it ignores, a renamed or `mut` parameter)
        return Some(format!("fn {id}'s signature changed (a renamed or `mut` parameter too)"));
    }
    if loud(oa) != loud(na) {
        return Some(format!("attributes of fn {id} changed"));
    }
    if ob != nb && ns.constness.is_some() {
        return Some(format!("const fn {id} changed: consts may be computed from it"));
    }
    None
}

/// The attributes that matter; of a `#[hit]`/`#[port]` fn's docs, the tag and the `inlines:` it reads.
fn loud(attrs: &[Attribute]) -> Vec<String> {
    let hit = registers(attrs);
    attrs.iter().filter_map(|a| {
        if !a.path().is_ident("doc") {
            return (!QUIET.iter().any(|q| a.path().is_ident(q))).then(|| toks(a));
        }
        let t = toks(a);
        let tag = t.split_once("port:").map(|(_, r)| r.trim_start().split(|c: char| !(c.is_alphanumeric() || "_.+".contains(c))).next().unwrap_or("").trim_end_matches('.').to_owned());
        tag.or_else(|| t.contains("inlines:").then_some(t)).filter(|_| hit)
    }).collect()
}

fn registers(attrs: &[Attribute]) -> bool {
    has_attr(attrs, "hit") || has_attr(attrs, "port")
}

/// Header → member → the block it is in.
type Blocks<'a> = BTreeMap<String, BTreeMap<String, (&'a ItemImpl, &'a ImplItem)>>;

fn blocks(items: &[Item]) -> Blocks<'_> {
    let mut out = Blocks::new();
    for i in items {
        let Item::Impl(im) = i else { continue };
        if gated(&im.attrs).is_none() {
            out.entry(header(im)).or_default().extend(im.items.iter().filter_map(|i| Some((ast::member(i)?, (im, i)))));
        }
    }
    out
}

fn impls(old: &[Item], new: &[Item], out: &mut Vec<String>) {
    let (was, now) = (blocks(old), blocks(new));
    for (h, ms) in &was {
        let here = now.get(h);
        for (m, (oi, o)) in ms {
            let Some((ni, n)) = here.and_then(|n| n.get(m)) else {
                if matches!(o, ImplItem::Fn(f) if registers(&f.attrs)) {
                    out.push(format!("port method {m} is gone, and its registration would stay"));
                }
                continue;
            };
            if loud(&oi.attrs) != loud(&ni.attrs) || toks(&oi.generics.where_clause) != toks(&ni.generics.where_clause) {
                out.push(format!("attributes or bounds of the impl around {m} changed"));
            }
            if let (ImplItem::Fn(o), ImplItem::Fn(n)) = (o, n) {
                out.extend(callee((&o.attrs, &o.sig, &toks(&o.block)), (&n.attrs, &n.sig, &toks(&n.block))));
            }
        }
    }
}


/// An import that changes what an unchanged type holds, or which trait's method an unchanged call means.
fn imports(old: &[Item], new: &[Item], out: &mut Vec<String>) {
    let rebound = ast::rebound(old, new);
    let before: BTreeSet<String> = old.iter().map(bare).collect();
    for i in new.iter().filter(|i| matches!(i, Item::Struct(_) | Item::Enum(_) | Item::Type(_)) && before.contains(&bare(i))) {
        if mentions(&toks(i), &rebound) {
            out.push(format!("{} names an import that changed", key(i).map_or_else(String::new, |k| format!("{} {}", k.0, k.1))));
        }
    }
    // imported and never named: a trait, for its methods; a glob may be one too
    let silent = |items: &[Item]| {
        let code: String = items.iter().filter(|i| !matches!(i, Item::Use(_))).map(|i| toks(i) + "\n").collect();
        let mut all = BTreeSet::new();
        items.iter().for_each(|i| if let Item::Use(u) = i { paths(&u.tree, "", &mut all) });
        all.retain(|(name, _)| name == "_" || name == "*" || !mentions(&code, &BTreeSet::from([name.clone()])));
        all.into_iter().map(|(_, p)| p).collect::<BTreeSet<_>>()
    };
    let (o, n) = (silent(old), silent(new));
    if o.difference(&n).next().is_some() && n.difference(&o).next().is_some() {
        out.push("a glob or trait import was swapped for another: unchanged calls may mean another method".into());
    }
}

fn paths(t: &UseTree, at: &str, out: &mut BTreeSet<(String, String)>) {
    match t {
        UseTree::Path(p) => paths(&p.tree, &format!("{at}::{}", p.ident), out),
        UseTree::Name(n) => _ = out.insert((n.ident.to_string(), format!("{at}::{}", n.ident))),
        UseTree::Rename(r) => _ = out.insert((r.rename.to_string(), format!("{at}::{}", r.ident))),
        UseTree::Glob(_) => _ = out.insert(("*".into(), format!("{at}::*"))),
        UseTree::Group(g) => g.items.iter().for_each(|t| paths(t, at, out)),
    }
}

#[cfg(test)]
#[path = "gaps_test.rs"]
mod tests;
