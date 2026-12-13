//! One changed fn or method as overlay text, with the redirect from its old body.

use std::collections::HashMap;

use proc_macro2::{Delimiter, TokenTree};
use quote::quote;
use syn::spanned::Spanned;
use syn::{FnArg, ImplItem, Item, ItemFn, ItemImpl};

use super::Gen;
use super::ast::{attrs_text, has_attr, mono, scope, slice, toks};
use crate::sig_at;

impl Gen {
    /// Adds `text` to `module`, under a `//@ <file>:<line>` marker.
    pub fn push(&mut self, module: &[String], at: &impl Spanned, text: String) {
        let mark = format!("//@ {}:{}\n", self.file, at.span().start().line);
        self.root.at(module).body.push(mark + &text);
    }

    pub fn free_fn(&mut self, module: &[String], f: &ItemFn, old: Option<&Item>, text: &str) {
        self.fns += 1;
        self.push(module, f, format!("{}pub {}", attrs_text(&f.attrs, text), &text[sig_at(&f.sig)..f.span().byte_range().end]));
        let Some(Item::Fn(old)) = old else { return };
        // a new signature: its callers had to change too, so they are in the overlay
        if toks(&old.sig) != toks(&f.sig) {
            return;
        }
        let emitted = module.last().is_some_and(|m| m == "emitted");
        if has_attr(&old.attrs, "inline") || (!mono(&f.sig) && !emitted) {
            self.forced.insert((scope(&f.vis, module), f.sig.ident.to_string()));
        }
        if !mono(&f.sig) && !emitted {
            return;
        }
        let (m, id, turbo) = (module.join("::"), &f.sig.ident, if emitted { "::<crate::emit::bind::EcsCx<'_>>" } else { "" });
        let patch = format!("v.push((::rsf_server::{m}::{id}{turbo} as *const () as usize, self::{id}{turbo} as *const () as usize, \"{m}::{id}\"));");
        self.root.at(module).patches.push(patch);
    }

    /// The method as one of an extension trait on the old type, so `self`, `Self` and `Self::R` stand as written.
    pub fn method(&mut self, module: &[String], im: &ItemImpl, f: &syn::ImplItemFn, replaces: bool, text: &str) {
        self.fns += 1;
        let t = format!("__Ov{}", self.ext_paths.len());
        self.ext_paths.push(format!("{}::{t}", module.join("::")));
        let id = f.sig.ident.to_string();
        let ours = if replaces { format!("__ov_{id}") } else { id.clone() };
        if has_attr(&f.attrs, "inline") {
            self.forced.insert((Vec::new(), format!(".{id}")));
        }
        let g = &im.generics;
        let lifetimes = if g.params.is_empty() { String::new() } else { format!("<{}>", g.lifetimes().map(|l| l.lifetime.to_string()).collect::<Vec<_>>().join(", ")) };
        let sup = im.trait_.as_ref().map_or("Sized".to_owned(), |t| format!("Sized + {}", toks(&t.1)));
        let ty = slice(text, &im.self_ty);
        // a trait method can't be const
        let start = f.sig.constness.map_or_else(|| sig_at(&f.sig), |c| c.span.byte_range().end);
        let (name, end) = (f.sig.ident.span().byte_range(), f.span().byte_range().end);
        let body = format!("{}{ours}{}", &text[start..name.start], &text[name.end..end]);
        let decl = declaration(f, &ours);
        let attrs = attrs_text(&f.attrs, text);
        self.push(module, f, format!("pub trait {t}{lifetimes}: {sup} {{ {decl}; }}\nimpl{lifetimes} {t}{lifetimes} for {ty} {{\n{attrs}{body}\n}}"));
        if !replaces {
            return;
        }
        self.redirected.insert(id.clone());
        let anon = |s: &str| g.lifetimes().fold(s.to_owned(), |s, l| s.replace(&l.lifetime.to_string(), "'_"));
        let from = match &im.trait_ {
            Some(tr) => format!("<{} as {}>::{id}", anon(ty), anon(&toks(&tr.1))),
            None => format!("<{}>::{id}", anon(ty)),
        };
        let patch = format!("v.push(({from} as *const () as usize, <{} as {t}{}>::{ours} as *const () as usize, \"{}::{id}\"));", anon(ty), anon(&lifetimes), module.join("::"));
        self.root.at(module).patches.push(patch);
    }

    /// `hand_fields.rs`' member macros: a member the hand impl took over only leaves; any other change is refused.
    pub fn generated(&mut self, old: &Item, new: &Item) {
        let (o, n) = (macro_members(old), macro_members(new));
        let file = self.file.clone();
        self.gone.extend(o.keys().filter(|k| !n.contains_key(*k)).map(|k| (file.clone(), k.clone())));
        if let Some((k, _)) = n.iter().find(|(k, v)| o.get(*k) != Some(*v)) {
            self.refuse(format!("generated member {k} changed"));
        }
    }
}

/// The trait's side of the method: plain names for its parameters, no `const`, no by-value `mut self`.
fn declaration(f: &syn::ImplItemFn, name: &str) -> String {
    let mut d = f.sig.clone();
    d.ident = syn::Ident::new(name, f.sig.ident.span());
    d.constness = None;
    for (i, a) in d.inputs.iter_mut().enumerate() {
        match a {
            FnArg::Typed(t) => {
                let (p, ty) = (quote::format_ident!("a{i}"), &t.ty);
                *t = syn::parse_quote! { #p: #ty };
            }
            FnArg::Receiver(r) if r.reference.is_none() => r.mutability = None,
            FnArg::Receiver(_) => {}
        }
    }
    toks(&d)
}

/// Method name → tokens, of a `macro_rules! T_X_generated { () => { <methods> } }`.
fn macro_members(i: &Item) -> HashMap<String, String> {
    let Item::Macro(m) = i else { return HashMap::new() };
    let braces = |t| if let TokenTree::Group(g) = t { (g.delimiter() == Delimiter::Brace).then(|| g.stream()) } else { None };
    let body = m.mac.tokens.clone().into_iter().find_map(braces).unwrap_or_default();
    let items = syn::parse2::<ItemImpl>(quote! { impl X { #body } }).map(|im| im.items).unwrap_or_default();
    items.iter().filter_map(|i| if let ImplItem::Fn(f) = i { Some((f.sig.ident.to_string(), toks(f))) } else { None }).collect()
}
