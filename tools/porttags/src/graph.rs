//! Name-level call graph of rsf-server's fns (and [`SRCS`]'): the instrumented port fns a changed non-port fn or
//! item reaches. Names only, no types: a `module::name` path resolves exactly (module = file
//! stem); a bare name only when few fns define it (`MAX_DEFS`) or few name it (`MAX_USERS`), else
//! within its own file. `UP` bounds the climb through non-port callers.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use crate::diff;
use crate::fns::{self, FnItem};

const UP: usize = 4;
const MAX_DEFS: usize = 3;
const MAX_USERS: usize = 12;

pub struct Graph {
    nodes: Vec<FnItem>,
    file: Vec<String>,
    by_name: HashMap<String, Vec<usize>>,
    users: HashMap<String, Vec<usize>>,
    /// Every fn, item and field name defined.
    names: HashSet<String>,
}

/// `crates/…/familiarity.rs` → `familiarity`; `…/clocks/mod.rs` → `clocks`.
pub fn module(path: &str) -> &str {
    let p = Path::new(path);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    match stem {
        "mod" | "lib" | "main" => p.parent().and_then(Path::file_name).and_then(|s| s.to_str()).unwrap_or_default(),
        s => s,
    }
}

/// Sources the graph spans: rsf-server, and the crates whose fns it calls into and that call back
/// through its trait impls (no port tags of their own: their changes reach rsf-server's port fns).
pub const SRCS: &[&str] = &[crate::lint::SRC, "crates/rsf-ai/src", "crates/rsf-deploy/src", "crates/rsf-vehicle/src"];

/// `crates/rsf-ai/src/x.rs` → `crates/rsf-ai`.
fn crate_of(path: &str) -> &str {
    path.match_indices('/').nth(1).map_or(path, |(i, _)| &path[..i])
}

/// Every [`SRCS`] file at `rev` (the working tree with `None`), test files and test items left out.
pub fn build(rev: Option<&str>) -> Result<Graph, String> {
    let mut files: Vec<String> = Vec::new();
    for src in SRCS {
        match rev {
            Some(r) => files.extend(diff::git(&["ls-tree", "-r", "--name-only", r, "--", src])?.lines().map(str::to_owned)),
            None if Path::new(src).is_dir() => {
                let mut v = Vec::new();
                crate::lint::rs_files(Path::new(src), &mut v)?;
                files.extend(v.into_iter().map(|p| p.to_string_lossy().into_owned()));
            }
            None => {}
        }
    }
    let mut g = Graph { nodes: Vec::new(), file: Vec::new(), by_name: HashMap::new(), users: HashMap::new(), names: HashSet::new() };
    for f in files.iter().filter(|f| f.ends_with(".rs") && !crate::select::is_test(f)) {
        let Some(ff) = diff::content(rev, f).and_then(|s| fns::parse(&s).ok()) else { continue };
        g.names.extend(ff.fns.iter().map(|n| n.ident.clone()).chain(ff.items.iter().map(|i| i.0.clone())));
        for n in ff.fns.iter().filter(|n| !ff.inert(n.sig_line)) {
            let i = g.nodes.len();
            g.by_name.entry(n.ident.clone()).or_default().push(i);
            g.by_name.entry(format!("{}::{}", module(f), n.ident)).or_default().push(i);
            n.refs.iter().for_each(|r| g.users.entry(r.clone()).or_default().push(i));
            g.nodes.push(n.clone());
            g.file.push(f.clone());
        }
    }
    Ok(g)
}

impl Graph {
    /// Whether any fn, item or field here is called `name`, or any fn body names it.
    pub fn knows(&self, name: &str) -> bool {
        self.names.contains(name) || self.users.contains_key(name)
    }

    fn tag(&self, i: usize) -> Option<String> {
        self.nodes[i].hit_tag().map(str::to_owned)
    }

    /// Fns `name` (bare or `module::name`) resolves to, from a body in `file`.
    fn defs(&self, name: &str, file: &str) -> Vec<usize> {
        let d = self.by_name.get(name).map_or(&[][..], Vec::as_slice);
        if name.contains("::") || d.len() <= MAX_DEFS {
            return d.to_vec();
        }
        let krate: Vec<usize> = d.iter().copied().filter(|i| crate_of(&self.file[*i]) == crate_of(file)).collect();
        if krate.len() <= MAX_DEFS { krate } else { d.iter().copied().filter(|i| self.file[*i] == file).collect() }
    }

    /// Fns naming `name` defined in `file`: `module::name` users, and bare-name users when few
    /// fns name it, else those in `file`.
    fn users_of(&self, name: &str, file: &str) -> Vec<usize> {
        let get = |k: &str| self.users.get(k).map_or(&[][..], Vec::as_slice);
        let mut v = get(&format!("{}::{name}", module(file))).to_vec();
        let bare = get(name);
        let krate: Vec<usize> = bare.iter().copied().filter(|i| crate_of(&self.file[*i]) == crate_of(file)).collect();
        match () {
            _ if bare.len() <= MAX_USERS => v.extend(bare),
            // the cap counts one crate's users, as before the graph spanned several
            _ if krate.len() <= MAX_USERS => v.extend(krate),
            _ => v.extend(bare.iter().copied().filter(|i| self.file[*i] == file)),
        }
        v
    }

    /// Tags of the instrumented fns `f` (in `file`) names in its body.
    fn down(&self, f: &FnItem, file: &str) -> impl Iterator<Item = String> {
        f.refs.iter().flat_map(move |r| self.defs(r, file)).filter_map(|i| self.tag(i))
    }

    /// [`Self::down`] plus [`Self::up`] of `f`.
    pub fn reach(&self, f: &FnItem, file: &str) -> BTreeSet<String> {
        let mut tags = self.up(&f.ident, file);
        tags.extend(self.down(f, file));
        tags
    }

    /// Tags of the instrumented fns naming `name` (a fn, type, field or const of `file`), through
    /// non-port fns naming it, up to `UP` levels; and of those the non-port ones call (a system
    /// with no port caller runs whenever its port callees do).
    pub fn up(&self, name: &str, file: &str) -> BTreeSet<String> {
        let mut tags = BTreeSet::new();
        let mut seen: HashSet<(String, String)> = HashSet::from([(name.to_owned(), file.to_owned())]);
        let mut frontier = vec![(name.to_owned(), file.to_owned())];
        for _ in 0..UP {
            let mut next = Vec::new();
            for (n, f) in &frontier {
                for i in self.users_of(n, f) {
                    match self.tag(i) {
                        Some(t) => _ = tags.insert(t),
                        None => {
                            tags.extend(self.down(&self.nodes[i], &self.file[i]));
                            let k = (self.nodes[i].ident.clone(), self.file[i].clone());
                            if seen.insert(k.clone()) {
                                next.push(k);
                            }
                        }
                    }
                }
            }
            frontier = next;
        }
        tags
    }

    /// [`Self::up`] from every fn naming `name` anywhere, however many: for a type several files define
    /// (each `WorldEnv`), where a name graph can't tell which one a user means.
    pub fn up_any(&self, name: &str) -> BTreeSet<String> {
        let mut tags = BTreeSet::new();
        for &i in self.users.get(name).map_or(&[][..], Vec::as_slice) {
            match self.tag(i) {
                Some(t) => _ = tags.insert(t),
                None => {
                    tags.extend(self.down(&self.nodes[i], &self.file[i]));
                    tags.extend(self.up(&self.nodes[i].ident, &self.file[i]));
                }
            }
        }
        tags
    }
}
