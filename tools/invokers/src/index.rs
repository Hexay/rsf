//! Names across the indexed crates: what a path in a module means, and the path another crate can
//! write for it.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use syn::{Item, ItemEnum, ItemFn, ItemStruct, ItemTrait, ItemType, UseTree, Visibility};

use crate::tree::{self, Module, is_pub};

pub enum Def {
    Struct(ItemStruct),
    Enum(ItemEnum),
    Fn(Box<ItemFn>),
    Trait(ItemTrait),
    Alias(ItemType),
    Const,
}

#[derive(Default)]
struct Scope {
    /// name → (full path, exported)
    uses: HashMap<String, (String, bool)>,
    globs: Vec<(String, bool)>,
}

#[derive(Default)]
pub struct Index {
    /// `rsf_ai::agent::props` → module; a crate root is its bare name.
    pub modules: HashMap<String, Module>,
    scopes: HashMap<String, Scope>,
    /// full path of the definition → it
    pub defs: HashMap<String, Def>,
    /// definition → a path every crate can write
    public: HashMap<String, String>,
}

fn name_of(it: &Item) -> Option<(String, &Visibility, Def)> {
    Some(match it {
        Item::Struct(s) => (s.ident.to_string(), &s.vis, Def::Struct(s.clone())),
        Item::Enum(s) => (s.ident.to_string(), &s.vis, Def::Enum(s.clone())),
        Item::Fn(f) => (f.sig.ident.to_string(), &f.vis, Def::Fn(Box::new(f.clone()))),
        Item::Trait(t) => (t.ident.to_string(), &t.vis, Def::Trait(t.clone())),
        Item::Type(t) => (t.ident.to_string(), &t.vis, Def::Alias(t.clone())),
        Item::Const(c) => (c.ident.to_string(), &c.vis, Def::Const),
        _ => return None,
    })
}

/// `crate::` / `self::` / `super::` from module `at`, spelled from the crate's name.
fn absolute(at: &str, segs: &[String]) -> Vec<String> {
    let mut base: Vec<String> = at.split("::").map(str::to_owned).collect();
    let mut rest = segs;
    match segs.first().map(String::as_str) {
        Some("crate") => {
            base.truncate(1);
            rest = &segs[1..];
        }
        Some("self") => rest = &segs[1..],
        Some("super") => {
            while rest.first().is_some_and(|s| s == "super") {
                base.pop();
                rest = &rest[1..];
            }
        }
        _ => return segs.to_vec(),
    }
    base.extend(rest.iter().cloned());
    base
}

fn flatten(at: &str, t: &UseTree, pre: &mut Vec<String>, exported: bool, out: &mut Scope) {
    match t {
        UseTree::Path(p) => {
            pre.push(p.ident.to_string());
            flatten(at, &p.tree, pre, exported, out);
            pre.pop();
        }
        UseTree::Name(n) => {
            let name = n.ident.to_string();
            let (bind, full) = if name == "self" {
                (pre.last().cloned().unwrap_or_default(), pre.clone())
            } else {
                (name.clone(), pre.iter().cloned().chain([name]).collect())
            };
            out.uses.insert(bind, (absolute(at, &full).join("::"), exported));
        }
        UseTree::Rename(r) => {
            let mut full = pre.clone();
            if r.ident != "self" {
                full.push(r.ident.to_string());
            }
            out.uses.insert(r.rename.to_string(), (absolute(at, &full).join("::"), exported));
        }
        UseTree::Glob(_) => out.globs.push((absolute(at, pre).join("::"), exported)),
        UseTree::Group(g) => g.items.iter().for_each(|t| flatten(at, t, pre, exported, out)),
    }
}

impl Index {
    /// Index the crate at `dir` as `name` (`rsf_ai`).
    pub fn add(&mut self, name: &str, dir: &Path) -> Result<(), String> {
        for m in tree::load(dir)? {
            let at = if m.path.is_empty() { name.to_owned() } else { format!("{name}::{}", m.path) };
            let mut scope = Scope::default();
            for it in &m.items {
                if let Item::Use(u) = it {
                    flatten(&at, &u.tree, &mut Vec::new(), is_pub(&u.vis), &mut scope);
                }
                if let Some((n, vis, def)) = name_of(it) {
                    let full = format!("{at}::{n}");
                    if m.public && is_pub(vis) {
                        self.public.insert(full.clone(), full.clone());
                    }
                    self.defs.insert(full, def);
                }
            }
            self.scopes.insert(at.clone(), scope);
            self.modules.insert(at, m);
        }
        Ok(())
    }

    /// Once every crate is in: the re-exports that make a private module's item public.
    pub fn link(&mut self) {
        let mut found = Vec::new();
        let mut mods: Vec<&String> = self.modules.keys().collect();
        mods.sort();
        for at in mods {
            if !self.modules[at].public {
                continue;
            }
            let Some(s) = self.scopes.get(at) else { continue };
            for (bind, (full, _)) in s.uses.iter().filter(|(_, u)| u.1) {
                if let Some(d) = self.definition(&self.rooted(at, full)) {
                    found.push((d, format!("{at}::{bind}")));
                }
            }
            for (g, _) in s.globs.iter().filter(|g| g.1) {
                let g = self.rooted(at, g);
                for d in self.defs.keys().filter(|d| d.rsplit_once("::").is_some_and(|(m, _)| m == g)) {
                    found.push((d.clone(), format!("{at}::{}", d.rsplit("::").next().unwrap_or_default())));
                }
            }
        }
        found.sort();
        for (d, p) in found {
            if self.exported(&d) {
                self.public.entry(d).or_insert(p);
            }
        }
    }

    /// The item itself is `pub` (a `pub use` of a narrower one doesn't compile).
    fn exported(&self, def: &str) -> bool {
        match self.defs.get(def) {
            Some(Def::Struct(s)) => is_pub(&s.vis),
            Some(Def::Enum(s)) => is_pub(&s.vis),
            Some(Def::Fn(s)) => is_pub(&s.vis),
            Some(Def::Trait(s)) => is_pub(&s.vis),
            Some(Def::Alias(s)) => is_pub(&s.vis),
            _ => false,
        }
    }

    /// The path other crates write for a definition; None = private.
    pub fn public(&self, def: &str) -> Option<&str> {
        self.public.get(def).map(String::as_str)
    }

    /// The definition an absolute path names, through `use`s.
    fn definition(&self, full: &str) -> Option<String> {
        self.follow(full, &mut HashSet::new())
    }

    fn follow(&self, full: &str, seen: &mut HashSet<String>) -> Option<String> {
        if self.defs.contains_key(full) {
            return Some(full.to_owned());
        }
        if !seen.insert(full.to_owned()) {
            return None;
        }
        let (m, n) = full.rsplit_once("::")?;
        self.look(m, n, seen)
    }

    fn look(&self, at: &str, name: &str, seen: &mut HashSet<String>) -> Option<String> {
        let here = format!("{at}::{name}");
        if self.defs.contains_key(&here) {
            return Some(here);
        }
        let s = self.scopes.get(at)?;
        if let Some((full, _)) = s.uses.get(name) {
            let full = self.rooted(at, full);
            return self.follow(&full, seen).or_else(|| self.modules.contains_key(&full).then_some(full));
        }
        s.globs.iter().find_map(|(g, _)| self.follow(&format!("{}::{name}", self.rooted(at, g)), seen))
    }

    /// A `use` path that starts at a submodule of `at` (`pub use vec::Quat`), from the crate.
    fn rooted(&self, at: &str, full: &str) -> String {
        let sub = format!("{at}::{}", full.split("::").next().unwrap_or(full));
        if self.modules.contains_key(&sub) { format!("{at}::{full}") } else { full.to_owned() }
    }

    /// What path `segs` written in module `at` names: a definition or module here, else the
    /// absolute path as written (`std::…`, an unindexed crate).
    pub fn resolve(&self, at: &str, segs: &[String]) -> String {
        let first = segs.first().cloned().unwrap_or_default();
        if matches!(first.as_str(), "crate" | "self" | "super") || self.modules.contains_key(&first) {
            let full = absolute(at, segs).join("::");
            return self.definition(&full).unwrap_or(full);
        }
        let head = self.look(at, &first, &mut HashSet::new()).or_else(|| {
            let sub = format!("{at}::{first}");
            self.modules.contains_key(&sub).then_some(sub)
        });
        let written = || self.scopes.get(at).and_then(|s| s.uses.get(&first)).map(|u| u.0.clone());
        let mut full = head.or_else(written).unwrap_or(first);
        for s in &segs[1..] {
            full = format!("{full}::{s}");
        }
        self.definition(&full).unwrap_or(full)
    }
}
