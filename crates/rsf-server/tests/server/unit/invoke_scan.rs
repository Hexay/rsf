//! The method names the server's sources put on `InvokeHandler`: every expression that ends up in a
//! `Key`'s method, followed back through params, bindings, consts, fields and called fns to its
//! `"Type.Method"` literals. It over-approximates (a fn's whole body counts), never drops a site:
//! one it can't resolve is in [`Scan::unresolved`].

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use syn::visit::{self, Visit};

pub struct Scan {
    /// Name → one `file` that schedules it.
    pub names: BTreeMap<String, String>,
    pub unresolved: Vec<String>,
}

type Ast<T> = &'static T;

struct Func {
    file: usize,
    sig: Ast<syn::Signature>,
    body: Ast<syn::Block>,
    /// Private, or a trait's host fn (its callers name another trait's method, the host this one's).
    local: bool,
    binds: Vec<(String, Ast<syn::Expr>)>,
}

#[derive(Default)]
struct Index {
    files: Vec<PathBuf>,
    uses: Vec<Vec<(String, Vec<String>)>>,
    consts: HashMap<String, Vec<(usize, Ast<syn::Expr>)>>,
    funcs: Vec<Func>,
    by_name: HashMap<String, Vec<usize>>,
    fields: HashMap<String, Vec<(usize, Option<usize>, Ast<syn::Expr>)>>,
    calls: Vec<Call>,
    /// `x.<list>.push((_, name))`: the list and its name expression.
    pushes: Vec<(String, (usize, Option<usize>, Ast<syn::Expr>))>,
    file: usize,
    func: Option<usize>,
}

struct Call {
    file: usize,
    func: Option<usize>,
    path: Vec<String>,
    /// A method call's args start at the signature's second input.
    receiver: bool,
    args: Vec<Ast<syn::Expr>>,
}

pub fn is_name(s: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p.starts_with(|c: char| c.is_ascii_uppercase() || c == '<') && p.chars().all(|c| c.is_alphanumeric() || "_<>|".contains(c));
    s.split_once('.').is_some_and(|(t, m)| part(t) && part(m))
}

fn segments(p: &syn::Path) -> Vec<String> {
    p.segments.iter().map(|s| s.ident.to_string()).collect()
}

fn use_tree(t: &syn::UseTree, at: &mut Vec<String>, out: &mut Vec<(String, Vec<String>)>) {
    match t {
        syn::UseTree::Path(p) => {
            at.push(p.ident.to_string());
            use_tree(&p.tree, at, out);
            at.pop();
        }
        syn::UseTree::Name(n) => out.push((n.ident.to_string(), at.iter().cloned().chain([n.ident.to_string()]).collect())),
        syn::UseTree::Rename(n) => out.push((n.rename.to_string(), at.iter().cloned().chain([n.ident.to_string()]).collect())),
        syn::UseTree::Group(g) => g.items.iter().for_each(|t| use_tree(t, at, out)),
        syn::UseTree::Glob(_) => {}
    }
}

#[derive(Default)]
struct PatIdents(Vec<String>);

impl Visit<'_> for PatIdents {
    fn visit_pat_ident(&mut self, p: &syn::PatIdent) {
        self.0.push(p.ident.to_string());
        visit::visit_pat_ident(self, p);
    }
}

impl Index {
    fn bind(&mut self, pat: &syn::Pat, to: Ast<syn::Expr>) {
        let mut ids = PatIdents::default();
        ids.visit_pat(pat);
        if let Some(f) = self.func {
            self.funcs[f].binds.extend(ids.0.into_iter().map(|i| (i, to)));
        }
    }

    fn enter(&mut self, vis: &syn::Visibility, sig: Ast<syn::Signature>, body: Ast<syn::Block>) {
        let local = matches!(vis, syn::Visibility::Inherited);
        let outer = self.func.replace(self.funcs.len());
        self.by_name.entry(sig.ident.to_string()).or_default().push(self.funcs.len());
        self.funcs.push(Func { file: self.file, sig, body, local, binds: Vec::new() });
        self.visit_block(body);
        self.func = outer;
    }

    /// The candidates of `path` among `all` (by file): the same file's for a bare name, else those
    /// under the module its last qualifier names; a unique one stands without either.
    fn pick<T: Copy>(&self, file: usize, path: &[String], all: &[(usize, T)]) -> Vec<T> {
        let mut path = path.to_vec();
        if let Some((_, full)) = self.uses[file].iter().find(|(n, _)| *n == path[0]) {
            path.splice(..1, full.iter().cloned());
        }
        let modules: Vec<&String> = path[..path.len() - 1].iter().filter(|m| !["super", "crate", "self", "Self"].contains(&m.as_str())).collect();
        let in_file: Vec<T> = all.iter().filter(|c| c.0 == file).map(|c| c.1).collect();
        if modules.is_empty() && !in_file.is_empty() {
            return in_file;
        }
        let under = |f: usize, m: &str| self.files[f].components().any(|c| c.as_os_str().to_string_lossy().trim_end_matches(".rs") == m);
        let named: Vec<T> = all.iter().filter(|c| modules.last().is_some_and(|m| under(c.0, m))).map(|c| c.1).collect();
        if named.is_empty() { all.iter().map(|c| c.1).collect() } else { named }
    }

    fn funcs_of(&self, file: usize, path: &[String]) -> Vec<usize> {
        let all: Vec<(usize, usize)> = self.by_name.get(path.last().unwrap()).into_iter().flatten().map(|&f| (self.funcs[f].file, f)).collect();
        let of = |f: usize| self.files[f].components().next();
        let imported = path.len() > 1 || self.uses[file].iter().any(|(n, _)| *n == path[0]);
        // an unimported bare free fn is its own crate's
        self.pick(file, path, &all).into_iter().filter(|&f| of(self.funcs[f].file) == of(file) || imported || matches!(self.funcs[f].sig.inputs.first(), Some(syn::FnArg::Receiver(_)))).collect()
    }
}

impl Visit<'static> for Index {
    fn visit_item_use(&mut self, u: Ast<syn::ItemUse>) {
        use_tree(&u.tree, &mut Vec::new(), &mut self.uses[self.file]);
    }
    fn visit_item_const(&mut self, c: Ast<syn::ItemConst>) {
        self.consts.entry(c.ident.to_string()).or_default().push((self.file, &c.expr));
    }
    fn visit_item_static(&mut self, c: Ast<syn::ItemStatic>) {
        self.consts.entry(c.ident.to_string()).or_default().push((self.file, &c.expr));
    }
    fn visit_impl_item_const(&mut self, c: Ast<syn::ImplItemConst>) {
        self.consts.entry(c.ident.to_string()).or_default().push((self.file, &c.expr));
    }
    fn visit_item_fn(&mut self, f: Ast<syn::ItemFn>) {
        self.enter(&f.vis, &f.sig, &f.block);
    }
    fn visit_impl_item_fn(&mut self, f: Ast<syn::ImplItemFn>) {
        self.enter(&f.vis, &f.sig, &f.block);
    }
    fn visit_local(&mut self, l: Ast<syn::Local>) {
        if let Some(i) = &l.init {
            self.bind(&l.pat, &i.expr);
        }
        visit::visit_local(self, l);
    }
    fn visit_expr_let(&mut self, l: Ast<syn::ExprLet>) {
        self.bind(&l.pat, &l.expr);
        visit::visit_expr_let(self, l);
    }
    fn visit_expr_for_loop(&mut self, l: Ast<syn::ExprForLoop>) {
        self.bind(&l.pat, &l.expr);
        visit::visit_expr_for_loop(self, l);
    }
    fn visit_expr_match(&mut self, m: Ast<syn::ExprMatch>) {
        m.arms.iter().for_each(|a| self.bind(&a.pat, &m.expr));
        visit::visit_expr_match(self, m);
    }
    fn visit_expr_struct(&mut self, s: Ast<syn::ExprStruct>) {
        let key = s.path.segments.last().is_some_and(|p| p.ident == "Key");
        for f in &s.fields {
            let syn::Member::Named(n) = &f.member else { continue };
            self.fields.entry(n.to_string()).or_default().push((self.file, self.func, &f.expr));
            if key && n == "method" {
                self.calls.push(Call { file: self.file, func: self.func, path: vec!["Key".into(), "named".into()], receiver: true, args: vec![&f.expr] });
            }
        }
        visit::visit_expr_struct(self, s);
    }
    fn visit_expr_call(&mut self, c: Ast<syn::ExprCall>) {
        if let syn::Expr::Path(p) = &*c.func {
            self.calls.push(Call { file: self.file, func: self.func, path: segments(&p.path), receiver: false, args: c.args.iter().collect() });
        }
        visit::visit_expr_call(self, c);
    }
    fn visit_expr_method_call(&mut self, c: Ast<syn::ExprMethodCall>) {
        for a in &c.args {
            if let syn::Expr::Closure(k) = a {
                k.inputs.iter().for_each(|p| self.bind(p, &c.receiver));
            }
        }
        if let (syn::Expr::Field(l), Some(syn::Expr::Tuple(t))) = (&*c.receiver, c.args.first())
            && let (syn::Member::Named(list), Some(name), true) = (&l.member, t.elems.last(), c.method == "push")
        {
            self.pushes.push((list.to_string(), (self.file, self.func, name)));
        }
        self.calls.push(Call { file: self.file, func: self.func, path: vec![c.method.to_string()], receiver: true, args: c.args.iter().collect() });
        visit::visit_expr_method_call(self, c);
    }
}

/// One expression followed to its names; `params`: the enclosing fn's `&'static str` inputs it reads.
struct Follow<'a> {
    ix: &'a Index,
    any: bool,
    file: usize,
    func: Option<usize>,
    names: BTreeSet<String>,
    params: BTreeSet<(usize, usize)>,
    seen: HashSet<(usize, usize)>,
}

#[derive(Default)]
struct NamesStr(bool);

impl Visit<'_> for NamesStr {
    fn visit_type_reference(&mut self, r: &syn::TypeReference) {
        self.0 |= is_str(&syn::Type::Reference(r.clone()), false);
        visit::visit_type_reference(self, r);
    }
}

/// `&'static str`, a `Key`'s method type; `any`: `&str` too.
fn is_str(t: &syn::Type, any: bool) -> bool {
    let syn::Type::Reference(r) = t else { return false };
    matches!(&*r.elem, syn::Type::Path(p) if p.path.is_ident("str")) && (any || r.lifetime.as_ref().is_some_and(|l| l.ident == "static"))
}

fn has_str(t: &syn::Type) -> bool {
    let mut v = NamesStr::default();
    v.visit_type(t);
    v.0
}

impl Follow<'_> {
    /// `f` at another place, once per target.
    fn at(&mut self, file: usize, func: Option<usize>, id: *const (), f: impl FnOnce(&mut Self)) {
        if !self.seen.insert((id as usize, func.unwrap_or(usize::MAX))) {
            return;
        }
        let was = (std::mem::replace(&mut self.file, file), std::mem::replace(&mut self.func, func));
        f(self);
        (self.file, self.func) = was;
    }

    fn consts(&mut self, path: &[String]) {
        let last = path.last().unwrap();
        if last.chars().any(char::is_lowercase) {
            return;
        }
        let all: Vec<_> = self.ix.consts.get(last).into_iter().flatten().map(|&(f, e)| (f, (f, e))).collect();
        for (f, e) in self.ix.pick(self.file, path, &all) {
            self.at(f, None, std::ptr::from_ref(e).cast(), |s| s.visit_expr(e));
        }
    }

    fn call(&mut self, path: &[String]) {
        for f in self.ix.funcs_of(self.file, path) {
            let func = &self.ix.funcs[f];
            if matches!(&func.sig.output, syn::ReturnType::Type(_, t) if has_str(t)) {
                let params = std::mem::take(&mut self.params);
                self.at(func.file, Some(f), std::ptr::from_ref(func.body).cast(), |s| s.visit_block(func.body));
                // the callee's own params are this call's args, visited with the call
                self.params = params;
            }
        }
    }
}

impl Visit<'static> for Follow<'_> {
    fn visit_lit_str(&mut self, l: Ast<syn::LitStr>) {
        self.names.extend(Some(l.value()).filter(|v| if self.any { !v.is_empty() } else { is_name(v) }));
    }
    fn visit_pat_ident(&mut self, p: Ast<syn::PatIdent>) {
        self.consts(&[p.ident.to_string()]);
    }
    fn visit_expr_path(&mut self, p: Ast<syn::ExprPath>) {
        let path = segments(&p.path);
        let last = path.last().unwrap();
        if path.len() == 1 && let Some(f) = self.func {
            let func = &self.ix.funcs[f];
            for (_, e) in func.binds.iter().filter(|(n, _)| n == last) {
                self.at(self.file, self.func, std::ptr::from_ref(*e).cast(), |s| s.visit_expr(e));
            }
            for (i, a) in func.sig.inputs.iter().enumerate() {
                let syn::FnArg::Typed(t) = a else { continue };
                if matches!(&*t.pat, syn::Pat::Ident(n) if n.ident == last) && is_str(&t.ty, self.any) {
                    self.params.insert((f, i));
                }
            }
        }
        self.consts(&path);
    }
    fn visit_expr_call(&mut self, c: Ast<syn::ExprCall>) {
        if let syn::Expr::Path(p) = &*c.func {
            self.call(&segments(&p.path));
        }
        c.args.iter().for_each(|a| self.visit_expr(a));
    }
    fn visit_expr_method_call(&mut self, c: Ast<syn::ExprMethodCall>) {
        self.call(&[c.method.to_string()]);
        self.visit_expr(&c.receiver);
        if !["filter", "find", "position", "any", "is_some_and"].iter().any(|m| c.method == m) {
            c.args.iter().for_each(|a| self.visit_expr(a));
        }
    }
    // what picks a value isn't one
    fn visit_expr_if(&mut self, i: Ast<syn::ExprIf>) {
        self.visit_block(&i.then_branch);
        i.else_branch.iter().for_each(|(_, e)| self.visit_expr(e));
    }
    fn visit_expr_match(&mut self, m: Ast<syn::ExprMatch>) {
        m.arms.iter().for_each(|a| self.visit_expr(&a.body));
    }
    fn visit_expr_field(&mut self, f: Ast<syn::ExprField>) {
        if let syn::Member::Named(n) = &f.member
            && ["method", "action"].iter().any(|m| n == m)
        {
            for &(file, func, e) in self.ix.fields.get(&n.to_string()).into_iter().flatten() {
                self.at(file, func, std::ptr::from_ref(e).cast(), |s| s.visit_expr(e));
            }
        }
        visit::visit_expr_field(self, f);
    }
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn index(crates: &Path) -> Index {
    let mut files = Vec::new();
    for c in std::fs::read_dir(crates).unwrap() {
        let src = c.unwrap().path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    files.sort();
    let mut ix = Index::default();
    for p in files {
        let text = std::fs::read_to_string(&p).unwrap();
        if !text.contains("nvoke") && !text.split('"').any(is_name) {
            continue;
        }
        let ast: Ast<syn::File> = Box::leak(Box::new(syn::parse_file(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))));
        ix.file = ix.files.len();
        ix.files.push(p.strip_prefix(crates).unwrap().to_path_buf());
        ix.uses.push(Vec::new());
        ix.visit_file(ast);
    }
    ix
}

/// The parsed `crates/*/src`.
pub struct Sources(Index);

impl Sources {
    pub fn read(crates: &Path) -> Self {
        Self(index(crates))
    }

    fn func(&self, file: &str, name: &str) -> usize {
        let ix = &self.0;
        ix.by_name[name].iter().copied().find(|&f| ix.files[ix.funcs[f].file].ends_with(file)).unwrap()
    }

    fn follow(&self, file: usize, func: Option<usize>, any: bool) -> Follow<'_> {
        Follow { ix: &self.0, any, file, func, names: BTreeSet::new(), params: BTreeSet::new(), seen: HashSet::new() }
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
        let mut f = self.follow(file, func, any);
        f.visit_expr(e);
        let path = self.0.files[file].display().to_string();
        if f.names.is_empty() && f.params.is_empty() {
            out.unresolved.push(format!("{path}: fn {}", func.map_or(String::new(), |f| self.0.funcs[f].sig.ident.to_string())));
        }
        f.names.into_iter().for_each(|n| drop(out.names.entry(n).or_insert_with(|| path.clone())));
        f.params
    }

    /// The names `file`'s fn `name` has match arms for.
    pub fn arms(&self, file: &str, name: &str) -> BTreeSet<String> {
        let func = self.func(file, name);
        let mut arms = Arms::default();
        arms.visit_block(self.0.funcs[func].body);
        let mut f = self.follow(self.0.funcs[func].file, None, true);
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
