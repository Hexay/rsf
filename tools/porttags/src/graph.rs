//! Name-level call graph of the fns of the workspace crates the replay links: the instrumented
//! fns a changed non-port fn or item reaches. Names only, no types: a `module::name` path
//! resolves exactly (module = file stem, `lib.rs` = the crate); a bare name only when few fns
//! define it (`MAX_DEFS`) or few name it (`MAX_USERS`), else within its own file. Counts are per
//! crate, so a crate's own resolution doesn't change as others grow; a name no fn of the
//! referring crate defines resolves in the others. `UP` bounds the climb through non-port callers.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use crate::diff;
use crate::fns::FnItem;

const UP: usize = 4;
const MAX_DEFS: usize = 3;
const MAX_USERS: usize = 12;

type Key = (usize, String);

pub struct Graph {
    nodes: Vec<FnItem>,
    file: Vec<String>,
    krate: Vec<usize>,
    roots: Vec<String>,
    by_name: HashMap<Key, Vec<usize>>,
    users: HashMap<Key, Vec<usize>>,
    /// rsf-io's `traced` names among the tags.
    io: HashSet<String>,
    /// `#[track]` tags.
    tracked: HashSet<String>,
    /// Type name → the fields (and their structs) whose type spells it, with their files.
    holders: HashMap<Key, Vec<(String, String)>>,
}

/// `crates/…/familiarity.rs` → `familiarity`; `…/clocks/mod.rs` → `clocks`; `crates/rsf-ai/src/lib.rs` → `rsf_ai`.
pub fn module(path: &str) -> String {
    let p = Path::new(path);
    let name = |p: Option<&Path>| p.and_then(Path::file_name).and_then(|s| s.to_str()).unwrap_or_default().to_owned();
    match p.file_stem().and_then(|s| s.to_str()).unwrap_or_default() {
        "mod" | "lib" | "main" => match name(p.parent()).as_str() {
            "src" => name(p.parent().and_then(Path::parent)).replace('-', "_"),
            d => d.to_owned(),
        },
        s => s.to_owned(),
    }
}

/// The workspace crate dirs (`crates/x/`) among the replay's closure: the graph's scope.
pub fn crate_roots(closure: &[String]) -> Vec<String> {
    let mut v: Vec<String> = closure.iter().filter(|d| d.starts_with("crates/")).cloned().collect();
    v.sort();
    v
}

fn files_at(rev: Option<&str>, root: &str) -> Result<Vec<String>, String> {
    let src = format!("{root}src");
    Ok(match rev {
        Some(r) => diff::git(&["ls-tree", "-r", "--name-only", r, "--", &src])?.lines().map(str::to_owned).collect(),
        None => {
            let mut v = Vec::new();
            if Path::new(&src).is_dir() {
                crate::lint::rs_files(Path::new(&src), &mut v)?;
            }
            v.into_iter().map(|p| p.to_string_lossy().into_owned()).collect()
        }
    })
}

/// Every source file of `roots` at `rev` (the working tree with `None`); test files, test items
/// and code outside the replay (`select::outside_replay`) left out.
pub fn build(rev: Option<&str>, roots: &[String]) -> Result<Graph, String> {
    let mut g = Graph { nodes: Vec::new(), file: Vec::new(), krate: Vec::new(), roots: roots.to_vec(), by_name: HashMap::new(), users: HashMap::new(), io: HashSet::new(), tracked: HashSet::new(), holders: HashMap::new() };
    for (k, root) in roots.iter().enumerate() {
        for f in files_at(rev, root)?.iter().filter(|f| f.ends_with(".rs") && !crate::select::is_test(f) && !crate::select::outside_replay(f)) {
            let Some(ff) = diff::content(rev, f).and_then(|s| crate::cover::parse_at(f, &s).ok()) else { continue };
            let m = module(f);
            for (field, adt, types) in &ff.fields {
                for t in types {
                    let h = g.holders.entry((k, t.clone())).or_default();
                    h.extend(field.iter().chain([adt]).map(|n| (n.clone(), f.clone())));
                }
            }
            for n in ff.fns.iter().filter(|n| !ff.inert(n.sig_line)) {
                let i = g.nodes.len();
                g.by_name.entry((k, n.ident.clone())).or_default().push(i);
                g.by_name.entry((k, format!("{m}::{}", n.ident))).or_default().push(i);
                n.refs.iter().for_each(|r| g.users.entry((k, r.clone())).or_default().push(i));
                if f.starts_with(crate::io::CRATE) {
                    g.io.extend(n.cover.iter().cloned());
                }
                if n.tracked {
                    g.tracked.insert(crate::cover::track_tag(f, n));
                }
                g.nodes.push(n.clone());
                g.file.push(f.clone());
                g.krate.push(k);
            }
        }
    }
    Ok(g)
}

impl Graph {
    pub fn is_io(&self, tag: &str) -> bool {
        self.io.contains(tag)
    }

    pub fn is_tracked(&self, tag: &str) -> bool {
        self.tracked.contains(tag)
    }

    fn krate_of(&self, file: &str) -> usize {
        self.roots.iter().position(|r| file.starts_with(r.as_str())).unwrap_or(usize::MAX)
    }

    fn get<'a, T>(m: &'a HashMap<Key, Vec<T>>, k: usize, name: &str) -> &'a [T] {
        m.get(&(k, name.to_owned())).map_or(&[][..], Vec::as_slice)
    }

    /// Fns `name` (bare or `module::name`) resolves to, from a body in `file`.
    fn defs(&self, name: &str, file: &str) -> Vec<usize> {
        let own = self.krate_of(file);
        let d = Self::get(&self.by_name, own, name);
        if !d.is_empty() {
            return if name.contains("::") || d.len() <= MAX_DEFS { d.to_vec() } else { d.iter().copied().filter(|i| self.file[*i] == file).collect() };
        }
        let other: Vec<usize> = (0..self.roots.len()).filter(|k| *k != own).flat_map(|k| Self::get(&self.by_name, k, name).iter().copied()).collect();
        if name.contains("::") || other.len() <= MAX_DEFS { other } else { Vec::new() }
    }

    /// Fns naming `name` defined in `file`: `module::name` users, and bare-name users when few
    /// fns of a crate name it, else (its own crate) those in `file`.
    fn users_of(&self, name: &str, file: &str) -> Vec<usize> {
        let (own, qual) = (self.krate_of(file), format!("{}::{name}", module(file)));
        let mut v = Vec::new();
        for k in 0..self.roots.len() {
            v.extend_from_slice(Self::get(&self.users, k, &qual));
            let bare = Self::get(&self.users, k, name);
            v.extend(bare.iter().copied().filter(|i| bare.len() <= MAX_USERS || (k == own && self.file[*i] == file)));
        }
        v
    }

    fn tags(&self, i: usize) -> &[String] {
        &self.nodes[i].cover
    }

    /// Tags of the instrumented fns `f` (in `file`) names in its body.
    fn down<'a>(&'a self, f: &'a FnItem, file: &'a str) -> impl Iterator<Item = String> + 'a {
        f.refs.iter().flat_map(move |r| self.defs(r, file)).flat_map(|i| self.tags(i).iter().cloned())
    }

    /// [`Self::down`] plus [`Self::up`] of `f`, and of its impl's type for a trait method.
    pub fn reach(&self, f: &FnItem, file: &str) -> BTreeSet<String> {
        let mut tags = self.up(&f.ident, file);
        tags.extend(self.down(f, file));
        if let Some(o) = f.owner.as_ref().filter(|_| f.trait_impl) {
            tags.extend(self.up(o, file));
        }
        tags
    }

    /// Tags of the instrumented fns naming `name` (a fn, type, field or const of `file`), through
    /// non-port fns naming it (and a trait method's type), up to `UP` levels; and of those the
    /// non-port ones call (a system with no port caller runs whenever its port callees do).
    pub fn up(&self, name: &str, file: &str) -> BTreeSet<String> {
        let mut tags = BTreeSet::new();
        let mut seen: HashSet<(String, String)> = HashSet::from([(name.to_owned(), file.to_owned())]);
        let mut frontier = vec![(name.to_owned(), file.to_owned())];
        for _ in 0..UP {
            let mut next = Vec::new();
            for (n, f) in &frontier {
                for h in (0..self.roots.len()).flat_map(|k| Self::get(&self.holders, k, n)) {
                    if seen.insert(h.clone()) {
                        next.push(h.clone());
                    }
                }
                for i in self.users_of(n, f) {
                    if self.tags(i).is_empty() {
                        let node = &self.nodes[i];
                        tags.extend(self.down(node, &self.file[i]));
                        let owner = node.owner.clone().filter(|_| node.trait_impl);
                        for k in [Some(node.ident.clone()), owner].into_iter().flatten().map(|n| (n, self.file[i].clone())) {
                            if seen.insert(k.clone()) {
                                next.push(k);
                            }
                        }
                    } else {
                        tags.extend(self.tags(i).iter().cloned());
                    }
                }
            }
            frontier = next;
        }
        tags
    }
}
