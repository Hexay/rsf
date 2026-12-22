//! A copy of a crate's source with `pub` on every module-level item, field and inherent method, so
//! another crate can name anything the original module can.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
use syn::spanned::Spanned as _;
use syn::{Attribute, Fields, ImplItem, Item, Signature, TraitItem, Visibility};

/// Makes `dst`'s `.rs` files `src`'s, publicized (a file that already holds the result is left, mtime
/// and all; one `src` lacks is deleted). `never_inline` also puts `#[inline(never)]` on every fn without an `inline` attribute:
/// a redirected fn then has no stale inlined copy (`overlay`). Returns the files under `dst` now.
/// Left private: a `use` of a local macro, private imports, items a macro generates.
pub fn publicize(src: &Path, dst: &Path, never_inline: bool) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    crate::walk(src, &mut files);
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let texts: Vec<(PathBuf, String)> = files.into_iter().map(|p| std::fs::read_to_string(&p).map_err(|e| at(&p, e)).map(|t| (p, t))).collect::<Result<_, _>>()?;
    let macros: HashSet<String> = texts.iter().flat_map(|(_, t)| t.match_indices("macro_rules! ").map(|(i, m)| ident_at(&t[i + m.len()..]))).collect();
    let mut out = Vec::new();
    for (p, t) in &texts {
        let to = dst.join(p.strip_prefix(src).map_err(|e| e.to_string())?);
        let new = text(t, &macros, never_inline);
        if std::fs::read_to_string(&to).ok().as_ref() != Some(&new) {
            to.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| at(&to, e))?;
            std::fs::write(&to, new).map_err(|e| at(&to, e))?;
        }
        out.push(to);
    }
    let mut there = Vec::new();
    crate::walk(dst, &mut there);
    for stale in there.iter().filter(|p| !out.contains(p)) {
        std::fs::remove_file(stale).map_err(|e| at(stale, e))?;
    }
    Ok(out)
}

/// One file's; a file that doesn't parse keeps its private items.
fn text(t: &str, macros: &HashSet<String>, never_inline: bool) -> String {
    let t = restricted(t, macros);
    let Ok(f) = syn::parse_file(&t) else { return t };
    let mut e = Edits { at: Vec::new(), never_inline };
    f.items.iter().for_each(|i| e.item(i));
    e.apply(&t)
}

fn ident_at(s: &str) -> String {
    s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect()
}

/// `pub(crate)` / `pub(super)` → `pub`, but for a `use` of a local macro (it can't be re-exported).
fn restricted(t: &str, macros: &HashSet<String>) -> String {
    let one = |l: &str| {
        let s = l.trim_start();
        let uses_macro = s.split_once(" use ").is_some_and(|(_, r)| r.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| macros.contains(w)));
        if s.starts_with("//") || uses_macro { l.to_owned() } else { in_path(&l.replace("pub(crate)", "pub").replace("pub(super)", "pub")) }
    };
    t.split_inclusive('\n').map(one).collect()
}

/// `pub(in a::b)` → `pub`.
fn in_path(l: &str) -> String {
    let mut parts = l.split("pub(in ");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |out, p| out + "pub" + p.split_once(')').map_or(p, |(_, rest)| rest))
}

fn sig_start(s: &Signature) -> usize {
    crate::sig_at(s)
}

struct Edits {
    at: Vec<(usize, &'static str)>,
    never_inline: bool,
}

impl Edits {
    fn apply(mut self, t: &str) -> String {
        // `#[inline(never)] ` sorts before `pub ` at one offset
        self.at.sort_unstable();
        let (mut out, mut from) = (String::with_capacity(t.len() + self.at.len() * 4), 0);
        for (i, what) in self.at {
            out.push_str(&t[from..i]);
            out.push_str(what);
            from = i;
        }
        out.push_str(&t[from..]);
        out
    }

    fn vis(&mut self, v: &Visibility, next: usize) {
        if matches!(v, Visibility::Inherited) {
            self.at.push((next, "pub "));
        }
    }

    fn never(&mut self, attrs: &[Attribute], v: &Visibility, next: usize) {
        if self.never_inline && !attrs.iter().any(|a| a.path().is_ident("inline")) {
            let start = if matches!(v, Visibility::Inherited) { next } else { v.span().byte_range().start };
            self.at.push((start, "#[inline(never)] "));
        }
    }

    fn fields(&mut self, f: &Fields) {
        for f in f {
            let next = f.ident.as_ref().map_or_else(|| f.ty.span(), |i| i.span());
            self.vis(&f.vis, next.byte_range().start);
        }
    }

    /// `thread_local! { static X: … }`: the only item macro whose items others name.
    fn thread_local(&mut self, body: TokenStream) {
        // a `static` after `pub`, or after the quote of `'static`, isn't one to mark
        let mut skip = false;
        for t in body {
            if let TokenTree::Ident(i) = &t
                && i == "static"
                && !skip
            {
                self.at.push((i.span().byte_range().start, "pub "));
            }
            skip = match &t {
                TokenTree::Ident(i) => i == "pub",
                TokenTree::Punct(p) => p.as_char() == '\'',
                _ => false,
            };
        }
    }

    fn item(&mut self, i: &Item) {
        let start = |s: proc_macro2::Span| s.byte_range().start;
        match i {
            Item::Fn(f) => {
                self.vis(&f.vis, sig_start(&f.sig));
                self.never(&f.attrs, &f.vis, sig_start(&f.sig));
            }
            Item::Const(c) if c.ident != "_" => self.vis(&c.vis, start(c.const_token.span)),
            Item::Static(s) => self.vis(&s.vis, start(s.static_token.span)),
            Item::Type(t) => self.vis(&t.vis, start(t.type_token.span)),
            Item::Enum(e) => self.vis(&e.vis, start(e.enum_token.span)),
            Item::Trait(t) => {
                self.vis(&t.vis, start(t.unsafety.map_or(t.trait_token.span, |u| u.span)));
                for i in &t.items {
                    if let TraitItem::Fn(f) = i
                        && f.default.is_some()
                    {
                        self.never(&f.attrs, &Visibility::Inherited, sig_start(&f.sig));
                    }
                }
            }
            Item::Struct(s) => {
                self.vis(&s.vis, start(s.struct_token.span));
                self.fields(&s.fields);
            }
            Item::Mod(m) => {
                self.vis(&m.vis, start(m.mod_token.span));
                m.content.iter().flat_map(|(_, c)| c).for_each(|i| self.item(i));
            }
            Item::Impl(im) => {
                let own = im.trait_.is_none();
                for i in &im.items {
                    match i {
                        ImplItem::Fn(f) => {
                            if own {
                                self.vis(&f.vis, sig_start(&f.sig));
                            }
                            self.never(&f.attrs, &f.vis, sig_start(&f.sig));
                        }
                        ImplItem::Const(c) if own => self.vis(&c.vis, start(c.const_token.span)),
                        _ => {}
                    }
                }
            }
            Item::Macro(m) if m.mac.path.is_ident("thread_local") => self.thread_local(m.mac.tokens.clone()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pubs(t: &str, never: bool) -> String {
        text(t, &HashSet::from(["rows".to_owned()]), never)
    }

    #[test]
    fn items_fields_methods_and_thread_locals_go_public() {
        assert_eq!(pubs("struct A { x: i32, pub(crate) y: B }", false), "pub struct A { pub x: i32, pub y: B }");
        assert_eq!(pubs("impl A { const fn f(&self) {} }", false), "impl A { pub const fn f(&self) {} }");
        assert_eq!(pubs("impl T for A { fn f(&self) {} }", false), "impl T for A { fn f(&self) {} }");
        assert_eq!(pubs("thread_local! { static X: &'static str = \"\"; pub static Y: i32 = 0; }", false), "thread_local! { pub static X: &'static str = \"\"; pub static Y: i32 = 0; }");
    }

    #[test]
    fn a_path_restriction_goes() {
        assert_eq!(pubs("pub(in crate::a::b) fn f(x: (u8, u8)) {}", false), "pub fn f(x: (u8, u8)) {}");
    }

    #[test]
    fn a_local_macro_import_stays() {
        assert_eq!(pubs("pub(crate) use rows;\n", false), "pub(crate) use rows;\n");
    }

    #[test]
    fn never_inline_goes_before_the_visibility_and_spares_inline_fns() {
        assert_eq!(pubs("fn f() {}\n#[inline]\npub fn g() {}", true), "#[inline(never)] pub fn f() {}\n#[inline]\npub fn g() {}");
    }
}
