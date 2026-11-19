//! The fns of one source file with their line ranges (syn + proc-macro2 span lines), `/// port:`
//! tags, impl owners and the names their bodies call or reference (`graph.rs`).

use std::collections::BTreeSet;

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Block, Meta, Signature, Visibility};

pub type Lines = (usize, usize);

#[derive(Debug, Clone)]
pub struct FnItem {
    pub ident: String,
    /// The `/// port:` tag.
    pub tag: Option<String>,
    /// 1-based, inclusive, doc lines and attributes included.
    pub lines: Lines,
    /// Where `#[hit]` goes: the signature's first line, below the attributes.
    pub sig_line: usize,
    /// Carries `#[hit]` or `#[port]`.
    pub instrumented: bool,
    /// Carries `#[track]` (a coverage bit only, `rsf_cover`).
    pub tracked: bool,
    /// const, or a trait declaration without a body: can't carry `#[hit]`.
    pub exempt: bool,
    /// The self type of the impl it is in.
    pub owner: Option<String>,
    /// In an `impl Trait for T`: callers may never name it (operators, `{:?}`, generics).
    pub trait_impl: bool,
    /// The inline `mod`s around it, outermost first.
    pub mods: Vec<String>,
    /// Last path segments of the calls, method calls and paths in the body.
    pub refs: BTreeSet<String>,
    /// The coverage tags a call records (`cover::parse_at`).
    pub cover: Vec<String>,
}

impl FnItem {
    /// The tag the coverage records it under: every non-exempt port fn has `#[hit]` once linted
    /// (so a revision from before the lint maps the same).
    pub fn hit_tag(&self) -> Option<&str> {
        self.tag.as_deref().filter(|_| self.instrumented || !self.exempt)
    }
}

#[derive(Debug, Default)]
pub struct FileFns {
    pub fns: Vec<FnItem>,
    /// Named non-fn items (struct, enum, const, static, type, trait), fields and variants.
    pub items: Vec<(String, Lines)>,
    /// `impl` blocks: self type and lines.
    pub impls: Vec<(String, Lines)>,
    /// `#[cfg(test)]` items, `use` and `mod x;` lines: changes there never move a replay by themselves.
    pub inert: Vec<Lines>,
    /// Fields as type users: (field name, its struct or enum, the type names it spells).
    pub fields: Vec<(Option<String>, String, BTreeSet<String>)>,
    ctx_impl: Vec<(Option<String>, bool)>,
    ctx_mods: Vec<String>,
    ctx_adt: Vec<String>,
}

fn inside(r: Lines, line: usize) -> bool {
    r.0 <= line && line <= r.1
}

impl FileFns {
    pub fn inert(&self, line: usize) -> bool {
        self.inert.iter().any(|r| inside(*r, line))
    }

    /// The innermost fn holding `line` that `keep` accepts.
    pub fn enclosing(&self, line: usize, keep: impl Fn(&FnItem) -> bool) -> Option<&FnItem> {
        self.fns.iter().filter(|f| keep(f) && inside(f.lines, line)).min_by_key(|f| f.lines.1 - f.lines.0)
    }

    /// The innermost named item or field holding `line`.
    pub fn item(&self, line: usize) -> Option<&(String, Lines)> {
        self.items.iter().filter(|i| inside(i.1, line)).min_by_key(|i| i.1.1 - i.1.0)
    }

    /// The fields, variants and consts declared inside `r`, besides the item spanning it.
    pub fn members(&self, r: Lines) -> impl Iterator<Item = &str> {
        self.items.iter().filter(move |i| i.1 != r && r.0 <= i.1.0 && i.1.1 <= r.1).map(|i| i.0.as_str())
    }

    /// The innermost `impl` holding `line`.
    pub fn impl_at(&self, line: usize) -> Option<&(String, Lines)> {
        self.impls.iter().filter(|i| inside(i.1, line)).min_by_key(|i| i.1.1 - i.1.0)
    }
}

pub fn parse(src: &str) -> Result<FileFns, String> {
    let file = syn::parse_file(src).map_err(|e| format!("{}: {e}", e.span().start().line))?;
    let mut v = FileFns::default();
    v.visit_file(&file);
    Ok(v)
}

/// The tag of the `/// port:` line, as rsf-port's `doc_tag` and rsre's ledger read it.
pub fn doc_tag(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().filter(|a| a.path().is_ident("doc")).find_map(|a| {
        let Meta::NameValue(nv) = &a.meta else { return None };
        let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) = &nv.value else { return None };
        let line = s.value();
        let rest = line.trim_start().strip_prefix("port:")?.trim_start();
        if !rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            return None;
        }
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+'))).unwrap_or(rest.len());
        Some(rest[..end].trim_end_matches('.').to_owned())
    })
}

fn is_cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| a.path().is_ident("cfg") && matches!(&a.meta, Meta::List(l) if l.tokens.to_string() == "test"))
}

fn has_attr(attrs: &[Attribute], names: &[&str]) -> bool {
    attrs.iter().any(|a| a.path().segments.last().is_some_and(|s| names.iter().any(|n| s.ident == n)))
}

fn lines(s: proc_macro2::Span) -> Lines {
    (s.start().line, s.end().line)
}

#[derive(Default)]
struct Refs(BTreeSet<String>);

impl<'a> Visit<'a> for Refs {
    fn visit_path(&mut self, p: &'a syn::Path) {
        let n = p.segments.len();
        if let Some(s) = p.segments.last() {
            self.0.insert(s.ident.to_string());
        }
        if n >= 2 {
            self.0.insert(format!("{}::{}", p.segments[n - 2].ident, p.segments[n - 1].ident));
        }
        visit::visit_path(self, p);
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        self.0.insert(m.method.to_string());
        visit::visit_expr_method_call(self, m);
    }

    fn visit_member(&mut self, m: &'a syn::Member) {
        if let syn::Member::Named(i) = m {
            self.0.insert(i.to_string());
        }
    }
}

impl FileFns {
    fn add(&mut self, attrs: &[Attribute], vis: &Visibility, sig: &Signature, body: Option<&Block>, span: proc_macro2::Span) {
        if is_cfg_test(attrs) {
            self.inert.push(lines(span));
        }
        let sig_line = match vis {
            Visibility::Inherited => sig.span().start().line,
            v => v.span().start().line,
        };
        let mut refs = Refs::default();
        if let Some(b) = body {
            refs.visit_block(b);
        }
        let (owner, trait_impl) = self.ctx_impl.last().cloned().unwrap_or_default();
        self.fns.push(FnItem {
            ident: sig.ident.to_string(),
            tag: doc_tag(attrs),
            lines: lines(span),
            sig_line,
            instrumented: has_attr(attrs, &["hit", "port"]),
            tracked: has_attr(attrs, &["track"]),
            exempt: sig.constness.is_some() || body.is_none(),
            owner,
            trait_impl,
            mods: self.ctx_mods.clone(),
            refs: refs.0,
            cover: Vec::new(),
        });
    }

    fn inert_if(&mut self, attrs: &[Attribute], span: proc_macro2::Span) {
        if is_cfg_test(attrs) {
            self.inert.push(lines(span));
        }
    }
}

impl<'a> Visit<'a> for FileFns {
    fn visit_item_fn(&mut self, i: &'a syn::ItemFn) {
        self.add(&i.attrs, &i.vis, &i.sig, Some(&i.block), i.span());
        visit::visit_item_fn(self, i);
    }

    fn visit_impl_item_fn(&mut self, i: &'a syn::ImplItemFn) {
        self.add(&i.attrs, &i.vis, &i.sig, Some(&i.block), i.span());
        visit::visit_impl_item_fn(self, i);
    }

    fn visit_trait_item_fn(&mut self, i: &'a syn::TraitItemFn) {
        self.add(&i.attrs, &Visibility::Inherited, &i.sig, i.default.as_ref(), i.span());
        visit::visit_trait_item_fn(self, i);
    }

    fn visit_item_mod(&mut self, i: &'a syn::ItemMod) {
        if i.content.is_none() {
            self.inert.push(lines(i.span()));
        }
        self.inert_if(&i.attrs, i.span());
        self.ctx_mods.push(i.ident.to_string());
        visit::visit_item_mod(self, i);
        self.ctx_mods.pop();
    }

    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        self.inert_if(&i.attrs, i.span());
        let owner = match &*i.self_ty {
            syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        };
        if let Some(o) = &owner {
            self.impls.push((o.clone(), lines(i.span())));
        }
        self.ctx_impl.push((owner, i.trait_.is_some()));
        visit::visit_item_impl(self, i);
        self.ctx_impl.pop();
    }

    fn visit_item_use(&mut self, i: &'a syn::ItemUse) {
        self.inert.push(lines(i.span()));
    }

    fn visit_item(&mut self, i: &'a syn::Item) {
        use syn::Item as I;
        let id = match i {
            I::Struct(s) => Some(&s.ident),
            I::Enum(s) => Some(&s.ident),
            I::Const(s) => Some(&s.ident),
            I::Static(s) => Some(&s.ident),
            I::Type(s) => Some(&s.ident),
            I::Trait(s) => Some(&s.ident),
            I::Union(s) => Some(&s.ident),
            _ => None,
        };
        if let Some(id) = id {
            self.items.push((id.to_string(), lines(i.span())));
        }
        let adt = matches!(i, I::Struct(_) | I::Enum(_) | I::Union(_));
        if let (true, Some(id)) = (adt, id) {
            self.ctx_adt.push(id.to_string());
        }
        visit::visit_item(self, i);
        if adt && id.is_some() {
            self.ctx_adt.pop();
        }
    }

    fn visit_field(&mut self, f: &'a syn::Field) {
        if let Some(id) = &f.ident {
            self.items.push((id.to_string(), lines(f.span())));
        }
        if let Some(adt) = self.ctx_adt.last().cloned() {
            let mut refs = Refs::default();
            refs.visit_type(&f.ty);
            self.fields.push((f.ident.as_ref().map(ToString::to_string), adt, refs.0));
        }
        visit::visit_field(self, f);
    }

    fn visit_variant(&mut self, v: &'a syn::Variant) {
        self.items.push((v.ident.to_string(), lines(v.span())));
        visit::visit_variant(self, v);
    }

    fn visit_impl_item_const(&mut self, c: &'a syn::ImplItemConst) {
        self.items.push((c.ident.to_string(), lines(c.span())));
        visit::visit_impl_item_const(self, c);
    }
}
