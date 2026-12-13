//! The overlay crate of an edit: the changed and new items only, each in a mirror of its module
//! (`pub use rsf_server::<module>::*` under them, so `super::`, `crate::` and private names resolve
//! as written), plus `__patches()`: (old fn, new fn) address pairs the runner redirects.
//! An edit it can't express faithfully is a `FULL` line, never a silent no-op.

mod ast;
mod emit;
mod node;

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use syn::{File, ImplItem, Item, ItemImpl};

use crate::modmap::{self, Module, gated};
use ast::{attrs, bare, has_attr, header, key, members, mentions, slice, toks};
use node::Node;

/// Callers pulled in for a changed const or generic fn before the normal build is the better deal.
const MAX_USERS: usize = 80;

struct Src {
    text: String,
    ast: File,
}

#[derive(Default)]
struct Gen {
    root: Node,
    full: Vec<String>,
    /// The file being read, for `FULL` lines and the `//@` markers fn-check.sh maps errors through.
    file: String,
    /// Names whose users must be compiled again (a changed const, a generic or inline fn).
    forced: BTreeSet<String>,
    /// (file, member) of trait impls that lost it: fine only if redirected from elsewhere.
    gone: Vec<(String, String)>,
    redirected: BTreeSet<String>,
    ext_paths: Vec<String>,
    fns: usize,
    /// FASTLOOP_ALL=1: every fn of the named files counts as changed.
    all: bool,
}

/// Writes the overlay; false when an edit needs the normal build (its `FULL` lines are printed).
pub fn run(map: &Path, old: &Path, new: &Path, out: &Path, files: &[&str]) -> Result<bool, String> {
    let map = modmap::load(map)?;
    let module = |f: &str| map.get(f).cloned().unwrap_or_else(|| modmap::by_convention(f));
    // a changed const or generic fn pulls in its users, which may be generic themselves: to a fixpoint
    let mut names = BTreeSet::new();
    let mut g = loop {
        let mut g = Gen { all: std::env::var_os("FASTLOOP_ALL").is_some(), ..Gen::default() };
        for f in files {
            g.changed_file(f, &module(f), read(&old.join(f))?, read(&new.join(f))?, &names);
        }
        if !names.is_empty() {
            g.users(new, files, &module, &names)?;
        }
        let before = names.len();
        names.append(&mut g.forced);
        if names.len() == before || !g.full.is_empty() {
            break g;
        }
    };
    let lost: Vec<String> = g.gone.iter().filter(|(_, m)| !g.redirected.contains(m)).map(|(f, m)| format!("{f}: {m} left its trait impl")).collect();
    g.full.extend(lost);
    // ancestors' imports and macros too: children reach them through `super::`; an include!d file shares its includer's module
    let paths = g.root.paths();
    for (f, m) in map.iter().filter(|(_, m)| paths.contains(&m.path)) {
        if let Some(src) = read(&new.join(f))? {
            g.root.at(&m.path).heads(&src.ast.items, &src.text);
        }
    }
    for f in files.iter().filter(|f| !map.contains_key(**f)) {
        if let Some(src) = read(&new.join(f))? {
            g.root.at(&module(f).path).heads(&src.ast.items, &src.text);
        }
    }
    g.full.iter().for_each(|w| println!("FULL {w}"));
    std::fs::write(out, g.root.render(&g.ext_paths)).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("overlay: {} fns compiled", g.fns);
    Ok(g.full.is_empty())
}

fn read(p: &Path) -> Result<Option<Src>, String> {
    let Ok(text) = std::fs::read_to_string(p) else { return Ok(None) };
    let ast = syn::parse_file(&text).map_err(|e| format!("{}:{}: {e}", p.display(), e.span().start().line))?;
    Ok(Some(Src { text, ast }))
}

impl Gen {
    fn refuse(&mut self, why: String) {
        let f = &self.file;
        self.full.push(format!("{f}: {why}"));
    }

    fn changed_file(&mut self, f: &str, m: &Module, old: Option<Src>, new: Option<Src>, names: &BTreeSet<String>) {
        f.clone_into(&mut self.file);
        if let Some(c) = &m.cfg {
            if c != "test" {
                self.refuse(format!("compiled only with {c}, which the artifact is built without"));
            }
            return;
        }
        let (oi, text) = (old.map(|o| o.ast.items).unwrap_or_default(), new.as_ref().map_or("", |n| &n.text));
        let ni = new.as_ref().map_or(&[][..], |n| &n.ast.items);
        self.items(&m.path, &oi, ni, text, names);
    }

    /// The fns outside `done` that mention one of `names`.
    fn users(&mut self, new: &Path, done: &[&str], module: &dyn Fn(&str) -> Module, names: &BTreeSet<String>) -> Result<(), String> {
        let before = self.fns;
        let mut files = Vec::new();
        crate::walk(new, &mut files);
        for p in files {
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            let rel = p.strip_prefix(new).unwrap_or(&p).to_string_lossy().into_owned();
            let m = module(&rel);
            if done.contains(&rel.as_str()) || m.cfg.is_some() || !mentions(&text, names) {
                continue;
            }
            let Some(src) = read(&p)? else { continue };
            // unchanged themselves: FASTLOOP_ALL must not count them
            let all = std::mem::take(&mut self.all);
            self.file = rel;
            self.items(&m.path, &src.ast.items, &src.ast.items, &src.text, names);
            self.all = all;
        }
        if self.fns - before > MAX_USERS {
            self.full.push(format!("{} fns use the changed {}", self.fns - before, names.iter().cloned().collect::<Vec<_>>().join(", ")));
        }
        Ok(())
    }

    fn items(&mut self, module: &[String], old: &[Item], new: &[Item], text: &str, names: &BTreeSet<String>) {
        let prev: HashMap<(&'static str, String), &Item> = old.iter().filter_map(|i| Some((key(i)?, i))).collect();
        let mut submits: Vec<String> = old.iter().filter(|i| matches!(i, Item::Macro(_)) && key(i).is_none()).map(bare).collect();
        let (was, now) = (members(old), members(new));
        let names = &names.union(&ast::rebound(old, new)).cloned().collect();
        for i in new {
            let k = key(i);
            let o = k.as_ref().and_then(|k| prev.get(k)).copied();
            let same = o.is_some_and(|o| bare(o) == bare(i));
            if let Some(c) = gated(attrs(i)) {
                if c != "test" && !same && !old.iter().any(|o| bare(o) == bare(i)) {
                    self.refuse(format!("{} is compiled only with {c}, which the artifact is built without", k.map_or("an item".into(), |k| k.1)));
                }
                continue;
            }
            match (i, k) {
                (Item::Fn(_), _) if same && !self.all && !mentions(&toks(i), names) => {}
                (Item::Fn(f), _) => self.free_fn(module, f, o, text),
                (Item::Const(c), Some(k)) if same && c.ident != "_" && !mentions(&toks(i), &without(names, &k.1)) => {}
                (Item::Const(_), None) => {}
                (_, Some(k)) if same && !matches!(i, Item::Const(_)) => {
                    // its layout, value or expansion follows the changed name
                    if mentions(&toks(i), &without(names, &k.1)) {
                        self.refuse(format!("{} {} uses a changed const or generic fn", k.0, k.1));
                    }
                }
                (Item::Const(c), Some(k)) => {
                    if o.is_some() {
                        self.forced.insert(k.1);
                    }
                    self.push(module, c, format!("pub const {}: {} = {};", c.ident, slice(text, &c.ty), slice(text, &c.expr)));
                }
                (_, Some(k)) => match o {
                    Some(o) if k.1.ends_with("_generated") => self.generated(o, i),
                    Some(_) => self.refuse(format!("{} {} changed", k.0, k.1)),
                    None if k.0 == "macro_rules" => {}
                    None => self.push(module, i, slice(text, i).to_owned()),
                },
                (Item::Mod(m), _) => {
                    let was = old.iter().find_map(|o| if let Item::Mod(o) = o { (o.ident == m.ident).then_some(o.content.as_ref()) } else { None }).flatten();
                    if let Some((_, c)) = &m.content {
                        self.items(&[module, &[m.ident.to_string()]].concat(), was.map_or(&[], |(_, c)| c), c, text, names);
                    }
                }
                (Item::Impl(im), _) => self.impl_(module, im, was.get(&header(im)), text, names),
                (Item::Macro(m), None) => {
                    let b = bare(i);
                    if let Some(at) = submits.iter().position(|o| *o == b) {
                        submits.swap_remove(at);
                    } else if ["thread_local", "emit_table", "include"].iter().any(|n| m.mac.path.is_ident(n)) {
                        self.refuse(format!("{}! changed", toks(&m.mac.path)));
                    } else {
                        self.push(module, i, slice(text, i).to_owned());
                    }
                }
                (Item::Use(_), _) => _ = self.root.at(module),
                _ => {}
            }
        }
        // a gone or replaced registration is still read from the base, and a gone port still answers its tag
        if let Some(o) = submits.first() {
            self.refuse(format!("registration `{}…` removed or replaced", o.chars().take(60).collect::<String>()));
        }
        let kept: BTreeSet<_> = new.iter().filter_map(key).collect();
        for (k, i) in prev.iter().filter(|(k, i)| k.0 == "fn" && !kept.contains(k) && gated(attrs(i)).is_none()) {
            if has_attr(attrs(i), "hit") || has_attr(attrs(i), "port") {
                self.refuse(format!("port fn {} removed or moved", k.1));
            }
        }
        for (h, ms) in was.iter().filter(|(h, _)| !h.starts_with("inherent")) {
            let here = now.get(h);
            let file = self.file.clone();
            self.gone.extend(ms.keys().filter(|m| !here.is_some_and(|n| n.contains_key(*m))).map(|m| (file.clone(), m.clone())));
        }
    }

    fn impl_(&mut self, module: &[String], im: &ItemImpl, old: Option<&HashMap<String, String>>, text: &str, names: &BTreeSet<String>) {
        let Some(old) = old else {
            self.push(module, im, slice(text, im).to_owned());
            self.redirected.extend(im.items.iter().filter_map(ast::member));
            return;
        };
        for i in &im.items {
            let was = old.get(&ast::member(i).unwrap_or_default());
            let same = ast::same_member(was, i);
            let ImplItem::Fn(f) = i else {
                if !same {
                    self.refuse(format!("{} of an impl changed", ast::member(i).unwrap_or_default()));
                }
                continue;
            };
            if same && !self.all && !mentions(&toks(f), names) {
                continue;
            }
            if let Some(c) = gated(&f.attrs) {
                if !same {
                    self.refuse(format!("method {} is compiled only with {c}, which the artifact is built without", f.sig.ident));
                }
                continue;
            }
            if ast::has_types(&im.generics) || !ast::mono(&f.sig) {
                self.refuse(format!("generic method {} {}", f.sig.ident, if same { "uses a changed const or generic fn" } else { "changed" }));
                continue;
            }
            self.method(module, im, f, was.is_some() || im.trait_.is_some(), text);
        }
    }
}
