//! A crate's module tree from its sources: every item with its module path and whether another
//! crate can name it.

use std::path::{Path, PathBuf};

use syn::{Attribute, Expr, ExprLit, Item, Lit, Meta, Visibility};

pub struct Module {
    /// `agent::props`; empty at the crate root.
    pub path: String,
    pub file: PathBuf,
    /// Every module on the path is `pub`.
    pub public: bool,
    pub items: Vec<Item>,
}

pub fn is_pub(v: &Visibility) -> bool {
    matches!(v, Visibility::Public(_))
}

fn str_attr(attrs: &[Attribute], name: &str) -> Option<String> {
    attrs.iter().find_map(|a| match &a.meta {
        Meta::NameValue(nv) if nv.path.is_ident(name) => match &nv.value {
            Expr::Lit(ExprLit { lit: Lit::Str(s), .. }) => Some(s.value()),
            _ => None,
        },
        _ => None,
    })
}

/// `#[cfg(test)]` or a feature gate: not in the crate the invokers link.
pub fn gated(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| a.path().is_ident("cfg"))
}

fn walk(file: &Path, dir: &Path, path: &str, public: bool, items: Vec<Item>, out: &mut Vec<Module>) -> Result<(), String> {
    let mut own = Vec::new();
    for it in items {
        let Item::Mod(m) = it else {
            own.push(it);
            continue;
        };
        if gated(&m.attrs) {
            continue;
        }
        let name = m.ident.to_string();
        let sub = if path.is_empty() { name.clone() } else { format!("{path}::{name}") };
        let public = public && is_pub(&m.vis);
        match m.content {
            Some((_, items)) => walk(file, &dir.join(&name), &sub, public, items, out)?,
            None => {
                let f = match str_attr(&m.attrs, "path") {
                    Some(p) => file.parent().unwrap_or(dir).join(p),
                    None => [dir.join(format!("{name}.rs")), dir.join(&name).join("mod.rs")]
                        .into_iter()
                        .find(|p| p.exists())
                        .ok_or_else(|| format!("{}: no file for mod {name}", file.display()))?,
                };
                // `x.rs` and `x/mod.rs` both keep their children under `x/`
                let sub_dir = if f.file_name().is_some_and(|n| n == "mod.rs") { f.parent().unwrap_or(dir).to_path_buf() } else { f.with_extension("") };
                walk(&f, &sub_dir, &sub, public, parse(&f)?, out)?;
            }
        }
    }
    out.push(Module { path: path.to_owned(), file: file.to_path_buf(), public, items: own });
    Ok(())
}

fn parse(f: &Path) -> Result<Vec<Item>, String> {
    let src = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
    syn::parse_file(&src).map(|f| f.items).map_err(|e| format!("{}: {e}", f.display()))
}

/// Every module of the crate at `root` (its directory).
pub fn load(root: &Path) -> Result<Vec<Module>, String> {
    let lib = root.join("src/lib.rs");
    let mut out = Vec::new();
    walk(&lib, &root.join("src"), "", true, parse(&lib)?, &mut out)?;
    Ok(out)
}
