//! `#[trace_locals]`: every `let` binding, assignment, `return` and the tail value of a fn logged
//! to `rsf_vectors::step` (file, line, name, exact bytes) when armed; one thread-local read per
//! statement otherwise. stepdiff's ours side (docs/oracle/STEPDIFF.md). Put it above `#[hit]`.

use proc_macro2::{Span, TokenStream as Tokens};
use quote::{ToTokens, quote_spanned};
use syn::spanned::Spanned;
use syn::visit_mut::{self, VisitMut};
use syn::{Attribute, BinOp, Block, Expr, Item, ItemFn, Pat, ReturnType, Stmt, Type};

/// `ret`: the name the fn's result is logged under (default `return`); a getter ours computes on
/// demand, named after the field vanilla stores, pairs with that store (STEPDIFF.md § Alignment).
pub fn expand(f: ItemFn, ret: Option<String>) -> Tokens {
    traced(f, ret).into_token_stream()
}

fn traced(mut f: ItemFn, ret: Option<String>) -> ItemFn {
    let name = ret.unwrap_or_else(|| "return".to_owned());
    let mut t = Tracer { ret: ret_ty(&f.sig.output), name, in_closure: false };
    t.visit_block_mut(&mut f.block);
    // an attributed tail (`#[cfg(..)] if ..`) can't move into a `let`: it stays a statement, unlogged
    if let Some(Stmt::Expr(tail, None)) = f.block.stmts.last_mut()
        && !matches!(tail.to_token_stream().into_iter().next(), Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == '#')
    {
        let span = tail.span();
        *tail = ret_value(span, tail, t.ret.as_ref(), &t.name);
    }
    f
}

/// The type a `let` can name for the fn's result: `"x".into()` has none until the return site
/// coerces it, and `let __rsf_ret` needs one. `impl Trait` can't be named in a `let`.
fn ret_ty(out: &ReturnType) -> Option<Type> {
    match out {
        ReturnType::Type(_, t) if !t.to_token_stream().to_string().contains("impl ") => Some((**t).clone()),
        _ => None,
    }
}

/// `f` traced when `RSF_TRACE_LOCALS` (read at expansion: comma-separated tags, `Type.*`, `*`)
/// names `tag`: how stepdiff traces `#[hit]`/`#[port]`/`#[cover]` fns without a source edit.
pub fn select(tag: &str, f: ItemFn) -> ItemFn {
    let list = std::env::var("RSF_TRACE_LOCALS").unwrap_or_default();
    let ty = tag.split_once('.').map_or(tag, |(t, _)| t);
    let hit = list.split(',').map(str::trim).any(|w| w == "*" || w == tag || w.strip_suffix(".*") == Some(ty));
    if hit { traced(f, None) } else { f }
}

/// Inside a fn body: makes rustc record `RSF_TRACE_LOCALS` as an env dependency of the crate, so
/// cargo re-expands [`select`] when it changes.
pub fn env_dep() -> Tokens {
    quote::quote! { const _: ::core::option::Option<&str> = ::core::option_env!("RSF_TRACE_LOCALS"); }
}

struct Tracer {
    ret: Option<Type>,
    name: String,
    in_closure: bool,
}

impl VisitMut for Tracer {
    fn visit_block_mut(&mut self, b: &mut Block) {
        let mut out = Vec::with_capacity(b.stmts.len() * 2);
        for mut s in std::mem::take(&mut b.stmts) {
            visit_mut::visit_stmt_mut(self, &mut s);
            let after = logged(&s);
            out.push(s);
            out.extend(after);
        }
        b.stmts = out;
    }

    fn visit_expr_mut(&mut self, e: &mut Expr) {
        let outer = self.in_closure;
        self.in_closure |= matches!(e, Expr::Closure(_) | Expr::Async(_));
        visit_mut::visit_expr_mut(self, e);
        self.in_closure = outer;
        if let Expr::Return(r) = e
            && let Some(v) = r.expr.as_mut()
        {
            let span = v.span();
            let (ty, name) = if self.in_closure { (None, "return") } else { (self.ret.as_ref(), self.name.as_str()) };
            **v = ret_value(span, v, ty, name);
        }
    }

    // closures are traced (env-style ports keep their body in one); a nested item is another fn
    fn visit_item_mut(&mut self, _: &mut Item) {}
}

/// The record statements following `s`: a `let`'s bound names, an assignment's places. They carry
/// `s`'s `#[cfg]`s, or a cfg'd-out `let` leaves them naming nothing.
fn logged(s: &Stmt) -> Vec<Stmt> {
    let (attrs, places): (&[Attribute], Vec<(String, Span, Tokens)>) = match s {
        Stmt::Local(l) => {
            let mut names = Vec::new();
            idents(&l.pat, &mut names);
            (&l.attrs, names.into_iter().map(|(n, span)| (n.to_string(), span, n.to_token_stream())).collect())
        }
        Stmt::Expr(Expr::Assign(a), Some(_)) => (&a.attrs, places(&a.left)),
        Stmt::Expr(Expr::Binary(b), Some(_)) if compound(&b.op) => (&b.attrs, places(&b.left)),
        _ => return Vec::new(),
    };
    let cfgs: Vec<&Attribute> = attrs.iter().filter(|a| a.path().is_ident("cfg")).collect();
    places.into_iter().map(|(n, span, place)| record(span, &n, &place, &cfgs)).collect()
}

/// An assignment's places: each element of a destructuring `(a, b) = ..` (a tuple of them would move out of
/// fields), none for `_`.
fn places(e: &Expr) -> Vec<(String, Span, Tokens)> {
    match e {
        Expr::Infer(_) => Vec::new(),
        Expr::Paren(p) => places(&p.expr),
        Expr::Tuple(t) => t.elems.iter().flat_map(places).collect(),
        _ => vec![(name(e), e.span(), e.to_token_stream())],
    }
}

fn compound(op: &BinOp) -> bool {
    matches!(
        op,
        BinOp::AddAssign(_) | BinOp::SubAssign(_) | BinOp::MulAssign(_) | BinOp::DivAssign(_) | BinOp::RemAssign(_)
            | BinOp::BitXorAssign(_) | BinOp::BitAndAssign(_) | BinOp::BitOrAssign(_) | BinOp::ShlAssign(_) | BinOp::ShrAssign(_)
    )
}

/// The by-value identifiers a pattern binds.
fn idents(p: &Pat, out: &mut Vec<(syn::Ident, Span)>) {
    match p {
        // `None`, `MAX`: a variant or const the pattern matches, not a binding
        Pat::Ident(i) if i.by_ref.is_none() && !i.ident.to_string().starts_with(char::is_uppercase) => {
            out.push((i.ident.clone(), i.ident.span()))
        }
        Pat::Type(t) => idents(&t.pat, out),
        Pat::Tuple(t) => t.elems.iter().for_each(|e| idents(e, out)),
        Pat::TupleStruct(t) => t.elems.iter().for_each(|e| idents(e, out)),
        Pat::Reference(r) => idents(&r.pat, out),
        _ => {}
    }
}

fn name(e: &Expr) -> String {
    e.to_token_stream().to_string().replace(' ', "")
}

/// `#[cfg..] if armed { record(file!(), line!(), name, bytes of place) }`, at `span`'s line.
fn record(span: Span, name: &dyn ToString, place: &Tokens, cfgs: &[&Attribute]) -> Stmt {
    let name = name.to_string();
    syn::parse_quote_spanned! {span=>
        #(#cfgs)*
        #[allow(unreachable_code)]
        if ::rsf_vectors::step::armed() {
            ::rsf_vectors::step::record(file!(), line!(), #name, ::rsf_vectors::step::val(&#place));
        }
    }
}

/// `{ let __rsf_ret: ty = v; <record name>; __rsf_ret }`
fn ret_value(span: Span, v: &Expr, ty: Option<&Type>, name: &str) -> Expr {
    let rec = record(span, &name, &quote_spanned! {span=> __rsf_ret}, &[]);
    match ty {
        Some(ty) => syn::parse_quote_spanned! {span=> { let __rsf_ret: #ty = #v; #rec __rsf_ret } },
        None => syn::parse_quote_spanned! {span=> { let __rsf_ret = #v; #rec __rsf_ret } },
    }
}
