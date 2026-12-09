//! The fns of one source file with their line ranges (syn + proc-macro2 span lines), `/// port:`
//! tags and the names their bodies call or reference (`graph.rs`).

use std::collections::BTreeSet;

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Block, Meta, Signature, Visibility};

#[derive(Debug, Clone)]
pub struct FnItem {
    pub ident: String,
    /// The `/// port:` tag.
    pub tag: Option<String>,
    /// 1-based, inclusive, doc lines and attributes included.
    pub lines: (usize, usize),
    /// Where `#[hit]` goes: the signature's first line, below the attributes.
    pub sig_line: usize,
    /// Carries `#[hit]`, `#[port]` or (rsf-unity) `#[cover]`.
    pub instrumented: bool,
    /// Carries `#[port]`: its calls are probe records named by the tag.
    pub port: bool,
    /// const, or a trait declaration without a body: can't carry `#[hit]`.
    pub exempt: bool,
    /// Last path segments of the calls, method calls and paths in the body.
    pub refs: BTreeSet<String>,
    /// A method's impl self type (last path segment).
    pub owner: Option<String>,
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
    /// Named non-fn items (struct, enum, const, static, type, trait) and struct fields.
    pub items: Vec<(String, (usize, usize))>,
    /// `#[cfg(test)]` items and `mod x;` lines: changes there never move a replay by themselves. Not `use`
    /// lines: a changed import can rebind which fn a name calls.
    pub inert: Vec<(usize, usize)>,
    /// `impl Trait for X` blocks: a fn or const added there can change behaviour no changed line names.
    pub trait_impls: Vec<(usize, usize)>,
    owners: Vec<Option<String>>,
}

impl FileFns {
    pub fn inert(&self, line: usize) -> bool {
        self.inert.iter().any(|r| r.0 <= line && line <= r.1)
    }

    pub fn in_trait_impl(&self, line: usize) -> bool {
        self.trait_impls.iter().any(|r| r.0 <= line && line <= r.1)
    }

    /// The innermost fn holding `line` that `keep` accepts.
    pub fn enclosing(&self, line: usize, keep: impl Fn(&FnItem) -> bool) -> Option<&FnItem> {
        self.fns.iter().filter(|f| keep(f) && f.lines.0 <= line && line <= f.lines.1).min_by_key(|f| f.lines.1 - f.lines.0)
    }

    /// The innermost named item or field holding `line`.
    pub fn item(&self, line: usize) -> Option<&str> {
        self.items.iter().filter(|i| i.1.0 <= line && line <= i.1.1).min_by_key(|i| i.1.1 - i.1.0).map(|i| i.0.as_str())
    }

    /// Every named item or field holding `line`, innermost first (a field, then its struct).
    pub fn items_at(&self, line: usize) -> Vec<&str> {
        let mut v: Vec<_> = self.items.iter().filter(|i| i.1.0 <= line && line <= i.1.1).collect();
        v.sort_by_key(|i| i.1.1 - i.1.0);
        v.into_iter().map(|i| i.0.as_str()).collect()
    }

    pub fn hit_tags(&self) -> impl Iterator<Item = &str> {
        self.fns.iter().filter_map(FnItem::hit_tag)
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

pub fn is_cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| a.path().is_ident("cfg") && matches!(&a.meta, Meta::List(l) if l.tokens.to_string() == "test"))
}

fn lines(s: proc_macro2::Span) -> (usize, usize) {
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
        self.fns.push(FnItem {
            ident: sig.ident.to_string(),
            tag: doc_tag(attrs),
            lines: lines(span),
            sig_line,
            instrumented: attrs.iter().any(|a| a.path().segments.last().is_some_and(|s| matches!(s.ident.to_string().as_str(), "hit" | "port" | "cover"))),
            port: attrs.iter().any(|a| a.path().segments.last().is_some_and(|s| s.ident == "port")),
            exempt: sig.constness.is_some() || body.is_none(),
            refs: refs.0,
            owner: self.owners.last().cloned().flatten(),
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
        visit::visit_item_mod(self, i);
    }

    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        self.inert_if(&i.attrs, i.span());
        let owner = match &*i.self_ty {
            syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        };
        if i.trait_.is_some() {
            self.trait_impls.push(lines(i.span()));
        }
        self.owners.push(owner);
        visit::visit_item_impl(self, i);
        self.owners.pop();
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
        visit::visit_item(self, i);
    }

    fn visit_field(&mut self, f: &'a syn::Field) {
        if let Some(id) = &f.ident {
            self.items.push((id.to_string(), lines(f.span())));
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
