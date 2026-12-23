//! One expression followed back to the names it can be.

use std::collections::{BTreeSet, HashSet};

use syn::visit::{self, Visit};

use super::index::{Index, segments};
use super::{Ast, is_name};

/// `params`: the enclosing fn's `&'static str` inputs the expression reads.
pub struct Follow<'a> {
    ix: &'a Index,
    any: bool,
    file: usize,
    func: Option<usize>,
    pub names: BTreeSet<String>,
    pub params: BTreeSet<(usize, usize)>,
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

impl<'a> Follow<'a> {
    pub fn new(ix: &'a Index, file: usize, func: Option<usize>, any: bool) -> Self {
        Self { ix, any, file, func, names: BTreeSet::new(), params: BTreeSet::new(), seen: HashSet::new() }
    }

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
