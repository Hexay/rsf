//! Every `/// port:` fn of an indexed crate, with how to call it or why nothing can.

use quote::ToTokens;
use syn::spanned::Spanned;
use syn::{Attribute, Block, Expr, ExprLit, FnArg, ImplItem, Item, Lit, Meta, Pat, ReturnType, Signature, TraitItem, Type};

use crate::index::Index;
use crate::reads::{Methods, Reads, idents};
use crate::tree::{gated, is_pub};
use crate::types::{Ty, Types, short};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum By {
    Value,
    Ref,
    Mut,
}

pub struct Param {
    pub name: String,
    pub by: By,
    pub ty: Ty,
    /// The fields the fn can reach, for a struct.
    pub reads: Reads,
}

pub struct Port {
    pub tags: Vec<String>,
    /// `crates/rsf-ai/src/x.rs:12`
    pub site: String,
    pub krate: String,
    /// What the invoker calls (`rsf_ai::agent::Agent::speed`).
    pub callee: String,
    pub params: Vec<Param>,
    pub ret: Option<Ty>,
    /// Nothing can call it.
    pub blocked: Option<String>,
}

/// Every tag of the item's `/// port:` lines.
fn tags(attrs: &[Attribute]) -> Vec<String> {
    let line = |a: &Attribute| {
        let Meta::NameValue(nv) = &a.meta else { return None };
        let Expr::Lit(ExprLit { lit: Lit::Str(s), .. }) = &nv.value else { return None };
        let s = s.value();
        let rest = s.trim_start().strip_prefix("port:")?.trim_start();
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+'))).unwrap_or(rest.len());
        let tag = rest[..end].trim_end_matches('.').replace('+', ".");
        tag.contains('.').then_some(tag)
    };
    attrs.iter().filter_map(line).collect()
}

/// The trait after `dyn` / `impl`, without its path.
fn env(words: &[&str]) -> String {
    let after = words.iter().skip_while(|w| !matches!(**w, "dyn" | "impl")).skip(1);
    after.into_iter().find(|w| w.starts_with(char::is_uppercase)).unwrap_or(&"?").to_string()
}

/// `T: Env<State = X> + Fn(usize)` → the first trait's name.
fn bound(g: &syn::TypeParam, krate: &str) -> String {
    let name = g.bounds.iter().find_map(|b| if let syn::TypeParamBound::Trait(t) = b { t.path.segments.last() } else { None }).map(|s| s.ident.to_string());
    match name {
        None => "no-invoker: generic fn".into(),
        Some(n) if n.starts_with("Fn") => "no-invoker: closure param".into(),
        Some(n) => format!("no-invoker: env {krate}::{n}"),
    }
}

struct Site<'a> {
    at: &'a str,
    file: &'a str,
    krate: &'a str,
    recv: Option<&'a str>,
}

pub struct Collect<'a> {
    pub ix: &'a Index,
    pub types: &'a Types<'a>,
    pub methods: &'a Methods<'a>,
}

impl Collect<'_> {
    fn param(&self, s: &Site, a: &FnArg, body: &Block) -> Result<Param, String> {
        let (name, by, ty) = match a {
            FnArg::Receiver(r) => {
                let d = s.recv.ok_or("no-invoker: self without a type")?;
                let by = if r.reference.is_none() { By::Value } else if r.mutability.is_some() { By::Mut } else { By::Ref };
                let p: Type = syn::parse_str(d.rsplit("::").next().unwrap_or(d)).map_err(|e| e.to_string())?;
                ("self".to_owned(), by, self.types.of(d.rsplit_once("::").map_or(s.at, |x| x.0), &p))
            }
            FnArg::Typed(t) => {
                let Pat::Ident(p) = &*t.pat else { return Err("no-invoker: pattern param".into()) };
                let text = t.ty.to_token_stream().to_string();
                let words: Vec<&str> = text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()).collect();
                if words.contains(&"Fn") || words.contains(&"FnMut") || words.contains(&"FnOnce") {
                    return Err("no-invoker: closure param".into());
                }
                if words.contains(&"dyn") || words.contains(&"impl") {
                    let tr = env(&words);
                    let d = self.ix.resolve(s.at, std::slice::from_ref(&tr));
                    return Err(format!("no-invoker: env {}", if d.contains("::") { short(&d) } else { tr }));
                }
                let name = p.ident.to_string();
                match &*t.ty {
                    Type::Reference(r) => {
                        let by = if r.mutability.is_some() { By::Mut } else { By::Ref };
                        match &*r.elem {
                            // lent from the owned form
                            Type::Path(p) if p.path.is_ident("str") => (name, by, Ty::Leaf("String".into())),
                            Type::Slice(sl) => match self.types.of(s.at, &sl.elem) {
                                Ty::Bad(w) | Ty::BadDefault(w) => return Err(w),
                                e => (name, by, Ty::List(Box::new(e))),
                            },
                            e => (name, by, self.types.of(s.at, e)),
                        }
                    }
                    t => (name, By::Value, self.types.of(s.at, t)),
                }
            }
        };
        if let Ty::Bad(w) | Ty::BadDefault(w) = ty {
            return Err(w);
        }
        let reads = if let Ty::Struct(d) = &ty { self.methods.reads(s.at, d, &name, body) } else { None };
        Ok(Param { name, by, ty, reads })
    }

    fn port(&self, s: &Site, attrs: &[Attribute], sig: &Signature, body: &Block, blocked: Option<String>) -> Option<Port> {
        let tags = tags(attrs);
        if tags.is_empty() {
            return None;
        }
        let name = sig.ident.to_string();
        let callee = match s.recv {
            Some(d) => format!("{}::{name}", self.ix.public(d).unwrap_or(d)),
            None => {
                let full = format!("{}::{name}", s.at);
                self.ix.public(&full).unwrap_or(&full).to_owned()
            }
        };
        let mut p = Port {
            tags,
            site: format!("{}:{}", s.file, sig.ident.span().start().line),
            krate: s.krate.to_owned(),
            callee,
            params: Vec::new(),
            ret: None,
            blocked,
        };
        if p.blocked.is_none() && (sig.unsafety.is_some() || sig.asyncness.is_some()) {
            p.blocked = Some("no-invoker: unsafe or async fn".into());
        }
        let typed = sig.generics.type_params().next();
        if let (None, Some(g)) = (&p.blocked, typed) {
            p.blocked = Some(bound(g, s.krate));
        }
        for a in &sig.inputs {
            if p.blocked.is_some() {
                break;
            }
            match self.param(s, a, body) {
                Ok(x) => p.params.push(x),
                Err(w) => p.blocked = Some(w),
            }
        }
        if let ReturnType::Type(_, t) = &sig.output {
            let t = if let Type::Reference(r) = &**t { &*r.elem } else { &**t };
            p.ret = Some(self.types.of(s.at, t));
        }
        Some(p)
    }

    pub fn of(&self, krate: &str, root: &str) -> Vec<Port> {
        let mut out = Vec::new();
        let mut mods: Vec<_> = self.ix.modules.iter().filter(|(at, _)| at.split("::").next() == Some(krate)).collect();
        mods.sort_by_key(|(at, _)| *at);
        for (at, m) in mods {
            let file = m.file.to_string_lossy();
            let file = file.strip_prefix(root).unwrap_or(&file).trim_start_matches('/').to_owned();
            let private = || Some("no-invoker: private fn".to_owned());
            for it in &m.items {
                match it {
                    Item::Fn(f) if !gated(&f.attrs) => {
                        let open = self.ix.public(&format!("{at}::{}", f.sig.ident)).is_some();
                        let s = Site { at, file: &file, krate, recv: None };
                        out.extend(self.port(&s, &f.attrs, &f.sig, &f.block, if open { None } else { private() }));
                    }
                    Item::Trait(t) => {
                        for f in &t.items {
                            let TraitItem::Fn(f) = f else { continue };
                            let empty = Block { brace_token: syn::token::Brace(f.span()), stmts: Vec::new() };
                            let s = Site { at, file: &file, krate, recv: None };
                            out.extend(self.port(&s, &f.attrs, &f.sig, &empty, Some("no-invoker: trait method".into())));
                        }
                    }
                    Item::Impl(i) if !gated(&i.attrs) => {
                        let Type::Path(p) = &*i.self_ty else { continue };
                        let def = self.ix.resolve(at, &idents(&p.path));
                        let why = if i.trait_.is_some() {
                            Some("no-invoker: trait method".to_owned())
                        } else if let Some(g) = i.generics.type_params().next() {
                            Some(bound(g, krate))
                        } else if self.ix.public(&def).is_none() {
                            Some(format!("no-invoker: private type {}", short(&def)))
                        } else {
                            None
                        };
                        let s = Site { at, file: &file, krate, recv: Some(&def) };
                        for f in &i.items {
                            let ImplItem::Fn(f) = f else { continue };
                            let why = why.clone().or_else(|| if is_pub(&f.vis) { None } else { private() });
                            out.extend(self.port(&s, &f.attrs, &f.sig, &f.block, why));
                        }
                    }
                    _ => {}
                }
            }
        }
        out
    }
}
