//! The `/// port:` fns of one source file, with their line ranges (syn + proc-macro2 span lines).

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Meta, Signature, Visibility};

#[derive(Debug, Clone)]
pub struct PortFn {
    pub tag: String,
    /// 1-based, inclusive, doc lines and attributes included.
    pub lines: (usize, usize),
    /// Where `#[hit]` goes: the signature's first line, below the attributes.
    pub sig_line: usize,
    /// Carries `#[hit]` or `#[port]`.
    pub instrumented: bool,
    /// const, or a trait declaration without a body: can't carry `#[hit]`.
    pub exempt: bool,
}

#[derive(Debug, Default)]
pub struct FileFns {
    pub fns: Vec<PortFn>,
    /// `#[cfg(test)]` items: changes there never reach a replay.
    pub tests: Vec<(usize, usize)>,
}

impl FileFns {
    pub fn in_test(&self, line: usize) -> bool {
        self.tests.iter().any(|r| r.0 <= line && line <= r.1)
    }

    /// The innermost instrumented fn holding `line` (a non-port helper nested in one counts as it).
    pub fn enclosing(&self, line: usize) -> Option<&PortFn> {
        self.fns
            .iter()
            .filter(|f| f.instrumented && f.lines.0 <= line && line <= f.lines.1)
            .min_by_key(|f| f.lines.1 - f.lines.0)
    }

    pub fn instrumented(&self) -> impl Iterator<Item = &PortFn> {
        self.fns.iter().filter(|f| f.instrumented)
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
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.')).unwrap_or(rest.len());
        Some(rest[..end].trim_end_matches('.').to_owned())
    })
}

fn is_cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg") && matches!(&a.meta, Meta::List(l) if l.tokens.to_string() == "test")
    })
}

fn lines(s: proc_macro2::Span) -> (usize, usize) {
    (s.start().line, s.end().line)
}

impl FileFns {
    fn add(&mut self, attrs: &[Attribute], vis: &Visibility, sig: &Signature, body: bool, span: proc_macro2::Span) {
        if is_cfg_test(attrs) {
            self.tests.push(lines(span));
        }
        let Some(tag) = doc_tag(attrs) else { return };
        let sig_line = match vis {
            Visibility::Inherited => sig.span().start().line,
            v => v.span().start().line,
        };
        let instrumented = attrs.iter().any(|a| a.path().segments.last().is_some_and(|s| s.ident == "hit" || s.ident == "port"));
        let exempt = sig.constness.is_some() || !body;
        self.fns.push(PortFn { tag, lines: lines(span), sig_line, instrumented, exempt });
    }
}

impl<'a> Visit<'a> for FileFns {
    fn visit_item_fn(&mut self, i: &'a syn::ItemFn) {
        self.add(&i.attrs, &i.vis, &i.sig, true, i.span());
        visit::visit_item_fn(self, i);
    }

    fn visit_impl_item_fn(&mut self, i: &'a syn::ImplItemFn) {
        self.add(&i.attrs, &i.vis, &i.sig, true, i.span());
        visit::visit_impl_item_fn(self, i);
    }

    fn visit_trait_item_fn(&mut self, i: &'a syn::TraitItemFn) {
        self.add(&i.attrs, &Visibility::Inherited, &i.sig, i.default.is_some(), i.span());
        visit::visit_trait_item_fn(self, i);
    }

    fn visit_item_mod(&mut self, i: &'a syn::ItemMod) {
        if is_cfg_test(&i.attrs) {
            self.tests.push(lines(i.span()));
        }
        visit::visit_item_mod(self, i);
    }

    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        if is_cfg_test(&i.attrs) {
            self.tests.push(lines(i.span()));
        }
        visit::visit_item_impl(self, i);
    }
}
