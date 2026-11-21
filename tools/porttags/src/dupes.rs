//! `porttags dupes`: vanilla methods tagged at more than one site (fn, or a non-fn item), by
//! `tagline::name`, with whether each site's fn is called. "Called" is name-level, as graph.rs:
//! some other fn names it bare (same file, or few fns define the name) or as `module::name`.

use std::collections::{BTreeMap, HashMap};

use crate::fns::{self, FileFns};
use crate::graph::module;
use crate::{sources, tagline};

/// A bare name defined by more fns than this is resolved within its file only.
const MAX_DEFS: usize = 3;

#[derive(Debug, PartialEq)]
pub struct Site {
    pub path: String,
    pub line: usize,
    /// The fn holding the tag line; `None` for a non-fn item.
    pub ident: Option<String>,
    pub callers: usize,
}

/// `(line, fn index)` of each method a `/// port:` line of `src` names; one entry per method and fn.
pub fn tag_sites(src: &str, ff: &FileFns) -> Vec<(String, usize, Option<usize>)> {
    let mut out: Vec<(String, usize, Option<usize>)> = Vec::new();
    for (i, l) in src.lines().enumerate() {
        let Some((tags, _)) = tagline::port_line(l).and_then(|(_, r)| tagline::split(r)) else { continue };
        if ff.inert(i + 1) {
            continue;
        }
        let at = ff.fns.iter().enumerate().filter(|(_, f)| f.lines.0 <= i + 1 && i < f.lines.1).min_by_key(|(_, f)| f.lines.1 - f.lines.0).map(|(k, _)| k);
        for t in tags.iter().map(|t| tagline::name(t).to_owned()) {
            if !out.iter().any(|(n, _, f)| *n == t && f.is_some() && *f == at) {
                out.push((t, i + 1, at));
            }
        }
    }
    out
}

/// Every method tagged at ≥2 sites at `rev` (the working tree with `None`).
pub fn find(rev: Option<&str>) -> Result<BTreeMap<String, Vec<Site>>, String> {
    let parsed: Vec<(String, String, FileFns)> =
        sources::rs_sources(rev)?.into_iter().filter_map(|(p, s)| fns::parse(&s).ok().map(|ff| (p, s, ff))).collect();
    let mut defs: HashMap<&str, usize> = HashMap::new();
    let mut users: HashMap<&str, Vec<(usize, usize)>> = HashMap::new();
    for (fi, (_, _, ff)) in parsed.iter().enumerate() {
        for (k, f) in ff.fns.iter().enumerate() {
            *defs.entry(&f.ident).or_default() += 1;
            f.refs.iter().for_each(|r| users.entry(r).or_default().push((fi, k)));
        }
    }
    let mut by: BTreeMap<String, Vec<Site>> = BTreeMap::new();
    for (fi, (p, src, ff)) in parsed.iter().enumerate() {
        for (t, line, at) in tag_sites(src, ff) {
            let ident = at.map(|k| ff.fns[k].ident.clone());
            let callers = at.map_or(0, |k| {
                let id = &ff.fns[k].ident;
                let qualified = users.get(format!("{}::{id}", module(p)).as_str()).map_or(0, Vec::len);
                let few = defs.get(id.as_str()).is_some_and(|n| *n <= MAX_DEFS);
                let bare = users.get(id.as_str()).map_or(0, |u| u.iter().filter(|(uf, uk)| (few || *uf == fi) && (*uf, *uk) != (fi, k)).count());
                qualified + bare
            });
            by.entry(t).or_default().push(Site { path: p.clone(), line, ident, callers });
        }
    }
    by.retain(|_, v| v.len() >= 2);
    Ok(by)
}

/// `porttags dupes [--rev REV]`.
pub fn dupes(rev: Option<&str>) -> Result<u8, String> {
    let by = find(rev)?;
    for (t, sites) in &by {
        println!("{t}");
        for s in sites {
            let what = match (&s.ident, s.callers) {
                (None, _) => "item".to_owned(),
                (Some(i), 0) => format!("{i}: uncalled"),
                (Some(i), n) => format!("{i}: called ({n} referencing fns)"),
            };
            println!("  {}:{}  {what}", s.path, s.line);
        }
    }
    let sites: usize = by.values().map(Vec::len).sum();
    println!("porttags dupes: {} methods tagged at {sites} sites", by.len());
    Ok(0)
}
