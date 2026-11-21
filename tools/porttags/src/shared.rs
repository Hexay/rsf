//! `porttags shared`: fns whose coverage hit is no proof. A hit (`#[hit]`/`#[port]` at entry, or
//! rsf-io's `trace::mark("T.M")` / `traced(_, "T.M", …)`) is recorded before the fn's own class
//! check, so it is suspect when the fn carries ≥2 `/// port:` tags (an attribute records only the
//! first) or a `match` on a kind/class with ≥2 specific arms follows it. `porttags progress` does
//! not count a suspect tag's coverage hits as verified (vectors still count).

use std::collections::BTreeSet;

use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Lit, Meta, MetaNameValue, Token};

use crate::fns::{doc_tag, is_cfg_test};
use crate::{sources, tagline};

#[derive(Debug, PartialEq)]
pub struct Shared {
    pub line: usize,
    pub ident: String,
    /// Every `/// port:` method, overload hints dropped.
    pub tags: Vec<String>,
    /// What its hits record.
    pub recorded: Vec<String>,
    /// The recorded tags whose hit is no proof.
    pub suspect: Vec<String>,
    /// The line of the first kind/class dispatch after a hit.
    pub dispatch: Option<usize>,
}

/// Every method a fn's `/// port:` doc lines name.
pub fn doc_tags(attrs: &[Attribute]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in attrs.iter().filter(|a| a.path().is_ident("doc")) {
        let Meta::NameValue(nv) = &a.meta else { continue };
        let Expr::Lit(syn::ExprLit { lit: Lit::Str(s), .. }) = &nv.value else { continue };
        let v = s.value();
        let Some(rest) = v.trim_start().strip_prefix("port:") else { continue };
        let Some((tags, _)) = tagline::split(rest.trim_start()) else { continue };
        for t in tags.iter().map(|t| tagline::name(t).to_owned()) {
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    out
}

/// `Some(tag)` when `attrs` hold `#[hit]`/`#[port]`: its `"T.M"` / `tag = "T.M"`, else the doc tag.
fn attr_hit(attrs: &[Attribute]) -> Option<String> {
    let a = attrs.iter().find(|a| a.path().segments.last().is_some_and(|s| s.ident == "hit" || s.ident == "port"))?;
    if let Ok(s) = a.parse_args::<syn::LitStr>() {
        return Some(s.value());
    }
    let explicit = a.parse_args_with(Punctuated::<MetaNameValue, Token![,]>::parse_terminated).ok().and_then(|opts| {
        opts.into_iter().find(|nv| nv.path.is_ident("tag")).and_then(|nv| match nv.value {
            Expr::Lit(syn::ExprLit { lit: Lit::Str(s), .. }) => Some(s.value()),
            _ => None,
        })
    });
    explicit.or_else(|| doc_tag(attrs))
}

/// One fn body's literal hits and kind/class dispatches; nested fns are scanned on their own.
#[derive(Default)]
struct Body {
    hits: Vec<(Pos, String)>,
    dispatch: Vec<Pos>,
}

/// `(line, column)`: arms often share the match's line.
type Pos = (usize, usize);

fn pos(s: proc_macro2::Span) -> Pos {
    (s.start().line, s.start().column)
}

fn lit_str(e: Option<&Expr>) -> Option<String> {
    match e? {
        Expr::Lit(syn::ExprLit { lit: Lit::Str(s), .. }) => Some(s.value()),
        _ => None,
    }
}

/// A match arm naming a variant or class (`Kind::A(..)`, `"Foo"`), not `_`, a binding or `Some(..)`.
fn specific(p: &syn::Pat) -> bool {
    use syn::Pat;
    let qualified = |p: &syn::Path| p.segments.len() >= 2;
    match p {
        Pat::Path(x) => qualified(&x.path),
        Pat::TupleStruct(x) => qualified(&x.path),
        Pat::Struct(x) => qualified(&x.path),
        Pat::Lit(x) => matches!(x.lit, Lit::Str(_)),
        Pat::Or(o) => o.cases.iter().any(specific),
        Pat::Reference(r) => specific(&r.pat),
        Pat::Paren(x) => specific(&x.pat),
        Pat::Ident(i) => i.subpat.as_ref().is_some_and(|(_, p)| specific(p)),
        _ => false,
    }
}

/// The lowercased identifiers of an expression.
#[derive(Default)]
struct Idents(String);

impl<'a> Visit<'a> for Idents {
    fn visit_ident(&mut self, i: &'a proc_macro2::Ident) {
        self.0.push_str(&i.to_string().to_lowercase());
        self.0.push(' ');
    }
}

impl<'a> Visit<'a> for Body {
    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        if let Expr::Path(p) = &*c.func {
            let name = p.path.segments.last().map(|s| s.ident.to_string());
            let arg = match name.as_deref() {
                Some("mark") => lit_str(c.args.first()),
                Some("traced") => lit_str(c.args.iter().nth(1)),
                _ => None,
            };
            if let Some(t) = arg {
                self.hits.push((pos(c.span()), t));
            }
        }
        visit::visit_expr_call(self, c);
    }

    fn visit_expr_match(&mut self, m: &'a syn::ExprMatch) {
        let mut ids = Idents::default();
        ids.visit_expr(&m.expr);
        let on = ids.0;
        if (on.contains("kind") || on.contains("class")) && m.arms.iter().filter(|a| specific(&a.pat)).count() >= 2 {
            self.dispatch.push(pos(m.span()));
        }
        visit::visit_expr_match(self, m);
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[derive(Default)]
struct Scan(Vec<Shared>);

impl Scan {
    fn add(&mut self, attrs: &[Attribute], sig: &syn::Signature, body: Option<&syn::Block>) {
        let tags = doc_tags(attrs);
        let mut b = Body::default();
        if let Some(bl) = body {
            b.visit_block(bl);
        }
        let attr = attr_hit(attrs).map(|t| (pos(sig.span()), t));
        let from_attr = usize::from(attr.is_some());
        let hits: Vec<(Pos, String)> = attr.into_iter().chain(b.hits).collect();
        let after = |p: Pos| b.dispatch.iter().copied().filter(|d| *d >= p).min();
        let dispatch = hits.iter().filter_map(|(p, _)| after(*p)).min().map(|d| d.0);
        let (mut recorded, mut suspect): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        for (i, (p, t)) in hits.iter().enumerate() {
            let multi = tags.len() >= 2 && i < from_attr;
            if (multi || after(*p).is_some()) && !suspect.contains(t) {
                suspect.push(t.clone());
            }
            if !recorded.contains(t) {
                recorded.push(t.clone());
            }
        }
        if tags.len() >= 2 || !suspect.is_empty() {
            self.0.push(Shared { line: sig.span().start().line, ident: sig.ident.to_string(), tags, recorded, suspect, dispatch });
        }
    }
}

impl<'a> Visit<'a> for Scan {
    fn visit_item_fn(&mut self, i: &'a syn::ItemFn) {
        if is_cfg_test(&i.attrs) {
            return;
        }
        self.add(&i.attrs, &i.sig, Some(&i.block));
        visit::visit_item_fn(self, i);
    }

    fn visit_impl_item_fn(&mut self, i: &'a syn::ImplItemFn) {
        if is_cfg_test(&i.attrs) {
            return;
        }
        self.add(&i.attrs, &i.sig, Some(&i.block));
        visit::visit_impl_item_fn(self, i);
    }

    fn visit_trait_item_fn(&mut self, i: &'a syn::TraitItemFn) {
        self.add(&i.attrs, &i.sig, i.default.as_ref());
        visit::visit_trait_item_fn(self, i);
    }

    fn visit_item_mod(&mut self, i: &'a syn::ItemMod) {
        if !is_cfg_test(&i.attrs) {
            visit::visit_item_mod(self, i);
        }
    }

    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        if !is_cfg_test(&i.attrs) {
            visit::visit_item_impl(self, i);
        }
    }
}

/// The shared fns of one file.
pub fn scan(src: &str) -> Result<Vec<Shared>, String> {
    let file = syn::parse_file(src).map_err(|e| format!("{}: {e}", e.span().start().line))?;
    let mut s = Scan::default();
    s.visit_file(&file);
    Ok(s.0)
}

/// `(path, fn)` of every shared fn at `rev` (the working tree with `None`); unparsable files skipped.
pub fn all(rev: Option<&str>) -> Result<Vec<(String, Shared)>, String> {
    let mut out = Vec::new();
    for (p, src) in sources::rs_sources(rev)? {
        if !src.contains("port:") && !src.contains("mark(") && !src.contains("traced(") {
            continue;
        }
        out.extend(scan(&src).unwrap_or_default().into_iter().map(|s| (p.clone(), s)));
    }
    Ok(out)
}

/// The tags whose coverage hit some shared fn records.
pub fn suspect_tags(rev: Option<&str>) -> Result<BTreeSet<String>, String> {
    Ok(all(rev)?.into_iter().flat_map(|(_, s)| s.suspect).collect())
}

/// `porttags shared [--rev REV]`.
pub fn shared(rev: Option<&str>) -> Result<u8, String> {
    let all = all(rev)?;
    for (p, s) in &all {
        let why = match (s.tags.len() >= 2, s.dispatch) {
            (true, Some(d)) => format!("{} tags, dispatch at :{d}", s.tags.len()),
            (true, None) => format!("{} tags", s.tags.len()),
            (false, Some(d)) => format!("dispatch at :{d}"),
            (false, None) => String::new(),
        };
        let rec = if s.recorded.is_empty() { "-".to_owned() } else { s.recorded.join(", ") };
        println!("{p}:{} {}  tags: {}  records: {rec}  suspect: {}  ({why})", s.line, s.ident, s.tags.join(", "), s.suspect.join(", "));
    }
    let suspect: BTreeSet<&String> = all.iter().flat_map(|(_, s)| &s.suspect).collect();
    let multi = all.iter().filter(|(_, s)| s.tags.len() >= 2).count();
    println!("porttags shared: {} fns ({multi} with ≥2 tags), {} suspect tags", all.len(), suspect.len());
    Ok(0)
}
