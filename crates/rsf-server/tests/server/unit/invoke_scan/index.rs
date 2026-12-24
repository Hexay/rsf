//! The parsed sources by what a name can come through: fns with their bindings, consts, struct
//! fields, calls and list pushes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use syn::visit::{self, Visit};

use super::{Ast, is_name};

pub struct Func {
    pub file: usize,
    pub sig: Ast<syn::Signature>,
    pub body: Ast<syn::Block>,
    /// Private, or a trait's host fn (its callers name another trait's method, the host this one's).
    pub local: bool,
    pub binds: Vec<(String, Ast<syn::Expr>)>,
}

/// An expression with its file and enclosing fn.
pub type Site = (usize, Option<usize>, Ast<syn::Expr>);

#[derive(Default)]
pub struct Index {
    pub files: Vec<PathBuf>,
    uses: Vec<Vec<(String, Vec<String>)>>,
    pub consts: HashMap<String, Vec<(usize, Ast<syn::Expr>)>>,
    pub funcs: Vec<Func>,
    pub by_name: HashMap<String, Vec<usize>>,
    pub fields: HashMap<String, Vec<Site>>,
    pub calls: Vec<Call>,
    /// `x.<list>.push((_, name))`: the list and its name expression.
    pub pushes: Vec<(String, Site)>,
    file: usize,
    func: Option<usize>,
}

pub struct Call {
    pub file: usize,
    pub func: Option<usize>,
    pub path: Vec<String>,
    /// A method call's args start at the signature's second input.
    pub receiver: bool,
    pub args: Vec<Ast<syn::Expr>>,
}

pub fn segments(p: &syn::Path) -> Vec<String> {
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
pub struct PatIdents(pub Vec<String>);

impl Visit<'_> for PatIdents {
    fn visit_pat_ident(&mut self, p: &syn::PatIdent) {
        self.0.push(p.ident.to_string());
        visit::visit_pat_ident(self, p);
    }
}

impl Index {
    /// Every `crates/*/src` file that can hold a method name.
    pub fn read(crates: &Path) -> Self {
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
    pub fn pick<T: Copy>(&self, file: usize, path: &[String], all: &[(usize, T)]) -> Vec<T> {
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

    pub fn funcs_of(&self, file: usize, path: &[String]) -> Vec<usize> {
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
