//! Which module each file of the crate is, following `mod x;`, `#[path]` and `include!`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use syn::{Attribute, Expr, Item, Lit, Meta};

/// A file's module, and the `cfg` it or an ancestor is behind when the artifact may leave it out.
#[derive(Clone, Default)]
pub struct Module {
    pub path: Vec<String>,
    pub cfg: Option<String>,
}

pub type Map = HashMap<String, Module>;

pub fn print(src: &Path) -> Result<(), String> {
    let src = &src.canonicalize().map_err(|e| format!("{}: {e}", src.display()))?;
    let mut rows = Vec::new();
    file(&src.join("lib.rs"), src, &Module::default(), &mut rows)?;
    for (p, m) in rows {
        println!("{}\t{}\t{}", p.strip_prefix(src).unwrap_or(&p).display(), m.path.join("::"), m.cfg.unwrap_or_default());
    }
    Ok(())
}

pub fn load(p: &Path) -> Result<Map, String> {
    let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let row = |l: &str| {
        let mut c = l.split('\t');
        let (f, m, cfg) = (c.next()?, c.next()?, c.next().unwrap_or(""));
        let path = m.split("::").filter(|s| !s.is_empty()).map(str::to_owned).collect();
        Some((f.to_owned(), Module { path, cfg: (!cfg.is_empty()).then(|| cfg.to_owned()) }))
    };
    Ok(t.lines().filter_map(row).collect())
}

/// A file the map doesn't have (new since the artifact): its path's module.
pub fn by_convention(f: &str) -> Module {
    Module { path: f.trim_end_matches(".rs").trim_end_matches("/mod").split('/').map(str::to_owned).collect(), cfg: None }
}

/// The first `cfg` on `test` or on a feature, but `emit`: the artifact has that one (fn-artifact.sh).
pub fn gated(attrs: &[Attribute]) -> Option<String> {
    let cfg = |a: &Attribute| {
        let Meta::List(l) = &a.meta else { return None };
        let t = l.tokens.to_string();
        (l.path.is_ident("cfg") && (t.contains("feature") || t == "test") && t != "feature = \"emit\"").then_some(t)
    };
    attrs.iter().find_map(cfg)
}

fn file(p: &Path, kids: &Path, module: &Module, out: &mut Vec<(PathBuf, Module)>) -> Result<(), String> {
    let t = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    out.push((p.to_owned(), module.clone()));
    let Ok(f) = syn::parse_file(&t) else { return Ok(()) };
    items(&f.items, p, kids, module, out)
}

fn items(list: &[Item], p: &Path, kids: &Path, module: &Module, out: &mut Vec<(PathBuf, Module)>) -> Result<(), String> {
    let dir = p.parent().unwrap_or(kids);
    for i in list {
        match i {
            Item::Mod(m) => {
                let name = m.ident.to_string();
                let path = module.path.iter().cloned().chain([name.clone()]).collect();
                let sub = Module { path, cfg: module.cfg.clone().or_else(|| gated(&m.attrs)) };
                if let Some((_, c)) = &m.content {
                    items(c, p, &kids.join(&name), &sub, out)?;
                } else if let Some(at) = path_attr(&m.attrs) {
                    let f = dir.join(at);
                    let kids = f.parent().unwrap_or(dir).to_owned();
                    file(&f, &kids, &sub, out)?;
                } else if kids.join(format!("{name}.rs")).exists() {
                    file(&kids.join(format!("{name}.rs")), &kids.join(&name), &sub, out)?;
                } else if kids.join(&name).join("mod.rs").exists() {
                    file(&kids.join(&name).join("mod.rs"), &kids.join(&name), &sub, out)?;
                }
            }
            Item::Macro(m) if m.mac.path.is_ident("include") => {
                if let Ok(l) = m.mac.parse_body::<syn::LitStr>() {
                    let at = dir.join(l.value());
                    out.push((at.canonicalize().unwrap_or(at), module.clone()));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn path_attr(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find_map(|a| match &a.meta {
        Meta::NameValue(nv) if nv.path.is_ident("path") => match &nv.value {
            Expr::Lit(l) => match &l.lit {
                Lit::Str(s) => Some(s.value()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}
