//! The overlay's module tree and its text.

use std::collections::{BTreeMap, BTreeSet};

use syn::{Item, Visibility};

use super::ast::{attrs, slice, toks};
use crate::modmap::gated;

#[derive(Default)]
pub struct Node {
    /// `use` and `macro_rules!` items, as written.
    head: BTreeSet<String>,
    pub body: Vec<String>,
    /// `__patches()` statements: (old fn, new fn, name) pushed for the runner.
    pub patches: Vec<String>,
    kids: BTreeMap<String, Node>,
}

impl Node {
    pub fn at(&mut self, p: &[String]) -> &mut Node {
        p.iter().fold(self, |n, k| n.kids.entry(k.clone()).or_default())
    }

    /// Every module of the tree, parents first.
    pub fn paths(&self) -> Vec<Vec<String>> {
        fn walk(n: &Node, at: &[String], out: &mut Vec<Vec<String>>) {
            for (k, kid) in &n.kids {
                let p = [at, std::slice::from_ref(k)].concat();
                out.push(p.clone());
                walk(kid, &p, out);
            }
        }
        let mut out = Vec::new();
        walk(self, &[], &mut out);
        out
    }

    /// The imports and macros of one file of this module.
    pub fn heads(&mut self, items: &[Item], text: &str) {
        for i in items.iter().filter(|i| gated(attrs(i)).is_none()) {
            match i {
                // a private import would hide the base module's public name of the same path from other overlay modules
                Item::Use(u) => {
                    let named = matches!(u.vis, Visibility::Inherited) && !toks(&u.tree).contains('*');
                    let tree = &text[u.use_token.span.byte_range().start..slice_end(u)];
                    _ = self.head.insert(if named { format!("pub(crate) {tree}") } else { slice(text, u).to_owned() });
                }
                Item::Macro(m) if m.ident.is_some() => _ = self.head.insert(slice(text, m).to_owned()),
                _ => {}
            }
        }
    }

    /// The crate root; `ext` = the extension traits' paths, in scope in every module; `drops` = the base
    /// registrations the runner unlinks, by symbol path.
    pub fn render(&self, ext: &[String], drops: &BTreeSet<String>) -> String {
        let mut s = String::from("#![allow(warnings, clippy::all)]\n#![recursion_limit = \"512\"]\npub use ::rsf_server::*;\n");
        let ext: String = ext.iter().map(|p| format!("use crate::{p} as _;\n")).collect();
        self.kids.iter().for_each(|(k, n)| n.module(k, std::slice::from_ref(k), &ext, &mut s));
        self.patch_fn(&mut s);
        s.push_str(&format!("pub const __DROPS: &[&str] = &{drops:?};\n").replace("&{", "&[").replace("};", "];"));
        s.push_str("include!(concat!(env!(\"FASTLOOP_TOOL\"), \"/runner.rs\"));\n");
        s
    }

    fn module(&self, name: &str, path: &[String], ext: &str, s: &mut String) {
        s.push_str(&format!("pub mod {name} {{\npub use ::rsf_server::{}::*;\n{ext}", path.join("::")));
        self.head.iter().for_each(|h| s.push_str(&format!("{h}\n")));
        self.kids.iter().for_each(|(k, n)| n.module(k, &[path, std::slice::from_ref(k)].concat(), ext, s));
        self.body.iter().for_each(|b| s.push_str(&format!("{b}\n\n")));
        self.patch_fn(s);
        s.push_str("}\n");
    }

    fn patch_fn(&self, s: &mut String) {
        s.push_str("pub fn __patches(v: &mut Vec<(usize, usize, &'static str)>) {\n");
        self.patches.iter().for_each(|p| s.push_str(&format!("    {p}\n")));
        self.kids.keys().for_each(|k| s.push_str(&format!("    self::{k}::__patches(v);\n")));
        s.push_str("}\n");
    }
}

fn slice_end(u: &syn::ItemUse) -> usize {
    syn::spanned::Spanned::span(u).byte_range().end
}
