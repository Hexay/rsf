//! The method names the server's sources put on `InvokeHandler`: every expression that ends up in a
//! `Key`'s method, followed back through params, bindings, consts, fields and called fns to its
//! `"Type.Method"` literals. It over-approximates (a fn's whole body counts), never drops a site:
//! one it can't resolve is in [`Scan::unresolved`].

mod follow;
mod index;

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::path::Path;

use syn::visit::{self, Visit};

use follow::Follow;
use index::{Index, PatIdents};

pub struct Scan {
    /// Name → one `file` that schedules it.
    pub names: BTreeMap<String, String>,
    pub unresolved: Vec<String>,
}

type Ast<T> = &'static T;

pub fn is_name(s: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p.starts_with(|c: char| c.is_ascii_uppercase() || c == '<') && p.chars().all(|c| c.is_alphanumeric() || "_<>|".contains(c));
    s.split_once('.').is_some_and(|(t, m)| part(t) && part(m))
}

/// The parsed `crates/*/src`.
pub struct Sources(Index);

impl Sources {
    pub fn read(crates: &Path) -> Self {
        Self(Index::read(crates))
    }

    fn func(&self, file: &str, name: &str) -> usize {
        let ix = &self.0;
        ix.by_name[name].iter().copied().find(|&f| ix.files[ix.funcs[f].file].ends_with(file)).unwrap()
    }

    /// Every name reaching input `arg` of `file`'s fn `name`; `any`: names of any shape, not only
    /// `Type.Method`. Callers in `within` only: another library's `invoke` is its own trait's, and its
    /// host names the method.
    pub fn reaching(&self, file: &str, name: &str, arg: usize, any: bool, within: &[&str]) -> Scan {
        let ix = &self.0;
        let mut out = Scan { names: BTreeMap::new(), unresolved: Vec::new() };
        let first = (self.func(file, name), arg);
        let (mut todo, mut done) = (VecDeque::from([first]), HashSet::from([first]));
        while let Some((sink, arg)) = todo.pop_front() {
            // a query or cancel schedules nothing
            if ["is_invoking", "cancel", "due"].iter().any(|q| ix.funcs[sink].sig.ident.to_string().starts_with(q)) {
                continue;
            }
            let method = matches!(ix.funcs[sink].sig.inputs.first(), Some(syn::FnArg::Receiver(_)));
            for c in ix.calls.iter().filter(|c| c.path.last().is_some_and(|n| ix.funcs[sink].sig.ident == n)) {
                // the translator's binding layer passes a delegate's name on
                if !within.iter().any(|w| ix.files[c.file].starts_with(w)) || ix.files[c.file].starts_with("rsf-io/src/emit/bind") {
                    continue;
                }
                let func = &ix.funcs[sink];
                // a closure (local or param) of the fn's name isn't the fn
                let shadowed = c.path.len() == 1 && !c.receiver && c.func.is_some_and(|f| {
                    let mut own = PatIdents(ix.funcs[f].binds.iter().map(|b| b.0.clone()).collect());
                    own.visit_signature(ix.funcs[f].sig);
                    own.0.contains(&c.path[0])
                });
                if shadowed || func.local && func.file != c.file {
                    continue;
                }
                let literal = c.receiver && c.path[0] == "Key";
                if !literal && (c.receiver != method || !ix.funcs_of(c.file, &c.path).contains(&sink)) {
                    continue;
                }
                let Some(e) = c.args.get(arg - usize::from(c.receiver)) else { continue };
                let was = out.unresolved.len();
                todo.extend(self.take(&mut out, c.file, c.func, e, any).into_iter().filter(|p| done.insert(*p)));
                out.unresolved[was..].iter_mut().for_each(|s| *s += &format!(" calling {} ({})", ix.funcs[sink].sig.ident, ix.files[ix.funcs[sink].file].display()));
            }
        }
        out
    }

    /// Every name pushed in a tuple on the field `list`.
    pub fn pushed(&self, list: &str) -> Scan {
        let mut out = Scan { names: BTreeMap::new(), unresolved: Vec::new() };
        for (file, func, e) in self.0.pushes.iter().filter(|p| p.0 == list).map(|p| p.1) {
            self.take(&mut out, file, func, e, true);
        }
        out
    }

    fn take(&self, out: &mut Scan, file: usize, func: Option<usize>, e: Ast<syn::Expr>, any: bool) -> BTreeSet<(usize, usize)> {
        let mut f = Follow::new(&self.0, file, func, any);
        f.visit_expr(e);
        let path = self.0.files[file].display().to_string();
        if f.names.is_empty() && f.params.is_empty() {
            out.unresolved.push(format!("{path}: fn {}", func.map_or(String::new(), |f| self.0.funcs[f].sig.ident.to_string())));
        }
        for n in f.names {
            out.names.entry(n).or_insert_with(|| path.clone());
        }
        f.params
    }

    /// The names `file`'s fn `name` has match arms for.
    pub fn arms(&self, file: &str, name: &str) -> BTreeSet<String> {
        let func = self.func(file, name);
        let mut arms = Arms::default();
        arms.visit_block(self.0.funcs[func].body);
        let mut f = Follow::new(&self.0, self.0.funcs[func].file, None, true);
        arms.0.iter().for_each(|p| f.visit_pat(p));
        f.names
    }
}

#[derive(Default)]
struct Arms(Vec<Ast<syn::Pat>>);

impl Visit<'static> for Arms {
    fn visit_arm(&mut self, a: Ast<syn::Arm>) {
        self.0.push(&a.pat);
        visit::visit_arm(self, a);
    }
}
