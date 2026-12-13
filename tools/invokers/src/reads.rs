//! Which fields of a struct parameter a fn can reach, through the fns and methods it hands it to.
//! Conservative: any use this can't follow (a macro, a closure, a copy, a trait call) is every field.

use std::collections::{BTreeSet, HashMap};

use syn::visit::{self, Visit};
use syn::{Block, Expr, ExprCall, ExprField, ExprMethodCall, FnArg, ImplItem, Item, Member, Pat, Signature, Type};

use crate::index::{Def, Index};

/// None = every field.
pub type Reads = Option<BTreeSet<String>>;

pub struct Methods<'a> {
    /// (type definition, method) → its module, signature and body
    by: HashMap<(String, String), (String, &'a Signature, &'a Block)>,
    pub ix: &'a Index,
}

pub fn idents(p: &syn::Path) -> Vec<String> {
    p.segments.iter().map(|s| s.ident.to_string()).collect()
}

impl<'a> Methods<'a> {
    pub fn new(ix: &'a Index) -> Self {
        let mut by = HashMap::new();
        for (at, m) in &ix.modules {
            for it in &m.items {
                let Item::Impl(i) = it else { continue };
                let Type::Path(p) = &*i.self_ty else { continue };
                if i.trait_.is_some() {
                    continue;
                }
                let ty = ix.resolve(at, &idents(&p.path));
                for f in &i.items {
                    if let ImplItem::Fn(f) = f {
                        by.insert((ty.clone(), f.sig.ident.to_string()), (at.clone(), &f.sig, &f.block));
                    }
                }
            }
        }
        Self { by, ix }
    }

    /// The fields of `ty` that param `name` of the fn can reach.
    pub fn reads(&self, at: &str, ty: &str, name: &str, body: &Block) -> Reads {
        let mut seen = BTreeSet::new();
        self.walk(at, ty, name, body, &mut seen)
    }

    fn walk(&self, at: &str, ty: &str, name: &str, body: &Block, seen: &mut BTreeSet<String>) -> Reads {
        let mut v = Walk { m: self, at, ty, name, out: BTreeSet::new(), all: false, seen };
        v.visit_block(body);
        (!v.all).then_some(v.out)
    }
}

struct Walk<'m, 'a, 's> {
    m: &'m Methods<'a>,
    at: &'m str,
    ty: &'m str,
    name: &'m str,
    out: BTreeSet<String>,
    all: bool,
    seen: &'s mut BTreeSet<String>,
}

/// Ident of param `i` (the receiver is `self`).
pub fn param_name(sig: &Signature, i: usize) -> Option<String> {
    match sig.inputs.iter().nth(i)? {
        FnArg::Receiver(_) => Some("self".into()),
        FnArg::Typed(t) => match &*t.pat {
            Pat::Ident(p) => Some(p.ident.to_string()),
            _ => None,
        },
    }
}

impl Walk<'_, '_, '_> {
    fn is_it(&self, e: &Expr) -> bool {
        match e {
            Expr::Path(p) => p.path.is_ident(self.name),
            Expr::Reference(r) => self.is_it(&r.expr),
            Expr::Paren(p) => self.is_it(&p.expr),
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.is_it(&u.expr),
            _ => false,
        }
    }

    fn into(&mut self, key: String, at: &str, sig: &Signature, body: &Block, param: usize) {
        let Some(name) = param_name(sig, param) else {
            self.all = true;
            return;
        };
        if !self.seen.insert(format!("{key}#{param}")) {
            return;
        }
        match self.m.walk(at, self.ty, &name, body, self.seen) {
            Some(f) => self.out.extend(f),
            None => self.all = true,
        }
    }
}

impl<'ast> Visit<'ast> for Walk<'_, '_, '_> {
    fn visit_expr_field(&mut self, e: &'ast ExprField) {
        if self.is_it(&e.base) {
            match &e.member {
                Member::Named(n) => _ = self.out.insert(n.to_string()),
                Member::Unnamed(_) => self.all = true,
            }
            return;
        }
        visit::visit_expr_field(self, e);
    }

    fn visit_expr_method_call(&mut self, e: &'ast ExprMethodCall) {
        e.args.iter().for_each(|a| self.visit_expr(a));
        if !self.is_it(&e.receiver) {
            return self.visit_expr(&e.receiver);
        }
        let name = e.method.to_string();
        match self.m.by.get(&(self.ty.to_owned(), name.clone())) {
            Some((at, sig, body)) => self.into(format!("{}::{name}", self.ty), at, sig, body, 0),
            None => self.all = true,
        }
    }

    fn visit_expr_call(&mut self, e: &'ast ExprCall) {
        let callee = if let Expr::Path(p) = &*e.func { Some(idents(&p.path)) } else { None };
        for (i, a) in e.args.iter().enumerate() {
            if !self.is_it(a) {
                self.visit_expr(a);
                continue;
            }
            let full = callee.as_ref().map(|c| self.m.ix.resolve(self.at, c));
            match full.as_ref().and_then(|f| self.m.ix.defs.get(f)) {
                Some(Def::Fn(f)) => {
                    let full = full.unwrap_or_default();
                    let at = full.rsplit_once("::").map_or("", |x| x.0).to_owned();
                    self.into(full.clone(), &at, &f.sig, &f.block, i);
                }
                _ => self.all = true,
            }
        }
        self.visit_expr(&e.func);
    }

    fn visit_expr_path(&mut self, e: &'ast syn::ExprPath) {
        // bare use: moved, copied, compared or captured whole
        self.all |= e.path.is_ident(self.name);
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        let word = |s: String| s.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == self.name);
        self.all |= word(m.tokens.to_string());
    }

    // a binding of the same name: which one a later use means isn't tracked
    fn visit_pat_ident(&mut self, p: &'ast syn::PatIdent) {
        self.all |= p.ident == self.name;
        visit::visit_pat_ident(self, p);
    }
}
