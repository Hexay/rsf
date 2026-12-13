//! Changed registrations (`inventory::submit!` and the macros over it): a module's all come again from
//! the overlay, and the runner unlinks the base's by symbol name (`__DROPS`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use syn::{Item, ItemMacro};

use super::ast::{attrs, key, slice};
use super::{Gen, read};
use crate::modmap::{Map, gated};

/// `macro_rules!` whose expansion is only registrations.
#[derive(Clone, Default)]
pub struct Registrars(BTreeSet<String>);

impl Registrars {
    /// Of both versions: an edit may add or drop the macro with its uses.
    pub fn load(old: &Path, new: &Path) -> Self {
        let (mut defs, mut files) = (BTreeMap::<String, bool>::new(), Vec::new());
        crate::walk(old, &mut files);
        crate::walk(new, &mut files);
        for p in files {
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            if !text.contains("macro_rules!") || !text.contains("submit!") {
                continue;
            }
            let Ok(f) = syn::parse_file(&text) else { continue };
            for i in &f.items {
                if let Item::Macro(ItemMacro { ident: Some(id), mac, .. }) = i {
                    // one name defined twice counts only if both are
                    *defs.entry(id.to_string()).or_insert(true) &= registers(&mac.tokens);
                }
            }
        }
        Self(defs.into_iter().filter(|(_, r)| *r).map(|(n, _)| n).collect())
    }

    pub fn is(&self, m: &ItemMacro) -> bool {
        let last = m.mac.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        m.ident.is_none() && (last == "submit" || self.0.contains(&last))
    }
}

/// Has a `submit`, and no item another fn could name: no `impl`, no `fn <name>`.
fn registers(t: &TokenStream) -> bool {
    fn scan(t: &TokenStream, submit: &mut bool, item: &mut bool) {
        let mut after_fn = false;
        for t in t.clone() {
            match &t {
                TokenTree::Group(g) => scan(&g.stream(), submit, item),
                TokenTree::Ident(i) => {
                    *submit |= i == "submit";
                    *item |= after_fn || ["impl", "struct", "enum", "trait"].iter().any(|k| i == k);
                }
                _ => {}
            }
            after_fn = matches!(&t, TokenTree::Ident(i) if i == "fn");
        }
    }
    let (mut submit, mut item) = (false, false);
    scan(t, &mut submit, &mut item);
    submit && !item
}

impl Gen {
    /// Every registration of `module`, from each of its files (it may `include!` some).
    pub fn reregister(&mut self, module: &[String], map: &Map, files: &[&str], new: &Path) -> Result<(), String> {
        let parent = |f: &str| map.get(f).map_or_else(|| crate::modmap::by_convention(f).path, |m| m.path.clone());
        let all: BTreeSet<&str> = map.keys().map(String::as_str).chain(files.iter().copied()).collect();
        for f in all {
            let at = parent(f);
            let Some(inner) = module.strip_prefix(at.as_slice()) else { continue };
            let Some(src) = read(&new.join(f))? else { continue };
            // an inline `mod` of this file, or the file itself
            let mut items = &src.ast.items[..];
            let mut found = true;
            for name in inner {
                let sub = items.iter().find_map(|i| if let Item::Mod(m) = i { (m.ident == name).then_some(m.content.as_ref()).flatten() } else { None });
                found &= sub.is_some();
                items = sub.map_or(&[], |(_, c)| c);
            }
            if !found {
                continue;
            }
            f.clone_into(&mut self.file);
            for i in items.iter().filter(|i| key(i).is_none() && gated(attrs(i)).is_none()) {
                if matches!(i, Item::Macro(m) if self.registrars.is(m)) {
                    self.push(module, i, slice(&src.text, i).to_owned());
                }
            }
        }
        self.drops.insert([module, &["_".into()]].concat().join("::"));
        Ok(())
    }
}
