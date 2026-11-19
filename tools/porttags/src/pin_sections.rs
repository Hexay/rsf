//! The `rsf.pins` sections the server reads: the JSON keys of `gather::pins::Full`, following
//! `#[serde(flatten)]` fields into their structs. A field whose type is a `…Pins` struct is a group:
//! its own keys are the sections, as `field.key` (`clock_ticks.turret`, `animals.bites`).

use std::collections::BTreeSet;

use syn::{Fields, Item, ItemStruct, Type};

const ROOT: (&str, &str) = ("gather/pins.rs", "Full");

/// The sections of the server source tree at `src` (`crates/rsf-server/src`), read through `read`.
pub fn sections(src: &str, read: &dyn Fn(&str) -> Option<String>) -> Result<BTreeSet<String>, String> {
    let mut out = BTreeSet::new();
    let module = module_of(ROOT.0);
    walk(src, read, &module, ROOT.1, "", &mut out, 0)?;
    Ok(out)
}

fn module_of(rel: &str) -> Vec<String> {
    let rel = rel.trim_end_matches(".rs").trim_end_matches("/mod");
    rel.split('/').map(str::to_owned).collect()
}

fn find_struct(src: &str, read: &dyn Fn(&str) -> Option<String>, module: &[String], name: &str) -> Result<ItemStruct, String> {
    let base = module.join("/");
    let (path, text) = [format!("{base}.rs"), format!("{base}/mod.rs")]
        .into_iter()
        .find_map(|p| read(&format!("{src}/{p}")).map(|t| (p, t)))
        .ok_or_else(|| format!("{src}/{base}.rs: not found (resolving `{name}`)"))?;
    let file = syn::parse_file(&text).map_err(|e| format!("{path}: {e}"))?;
    file.items
        .into_iter()
        .find_map(|i| match i {
            Item::Struct(s) if s.ident == name => Some(s),
            _ => None,
        })
        .ok_or_else(|| format!("{path}: no struct {name} (pin structs must be named by a crate::/super::/self:: path or live in the same file)"))
}

/// The module and struct a field type names, relative to `module`; `None` for non-path types.
fn resolve(module: &[String], ty: &Type) -> Option<(Vec<String>, String)> {
    let Type::Path(tp) = ty else { return None };
    let segs: Vec<String> = tp.path.segments.iter().map(|s| s.ident.to_string()).collect();
    let (name, mods) = segs.split_last()?;
    let mut at: Vec<String> = module.to_vec();
    let mut rest = mods;
    match mods.first().map(String::as_str) {
        Some("crate") => {
            at.clear();
            rest = &mods[1..];
        }
        Some("self") => rest = &mods[1..],
        Some("super") => {
            while rest.first().is_some_and(|s| s == "super") {
                at.pop();
                rest = &rest[1..];
            }
        }
        Some(_) => return None,
        None => {}
    }
    at.extend(rest.iter().cloned());
    Some((at, name.clone()))
}

struct Serde {
    skip: bool,
    flatten: bool,
    rename: Option<String>,
}

fn serde_attrs(attrs: &[syn::Attribute]) -> Serde {
    let mut s = Serde { skip: false, flatten: false, rename: None };
    for a in attrs.iter().filter(|a| a.path().is_ident("serde")) {
        let _ = a.parse_nested_meta(|m| {
            if m.path.is_ident("skip") || m.path.is_ident("skip_deserializing") {
                s.skip = true;
            } else if m.path.is_ident("flatten") {
                s.flatten = true;
            } else if m.path.is_ident("rename") {
                s.rename = Some(m.value()?.parse::<syn::LitStr>()?.value());
            } else if m.input.peek(syn::Token![=]) {
                m.value()?.parse::<syn::Expr>()?;
            }
            Ok(())
        });
    }
    s
}

fn walk(
    src: &str,
    read: &dyn Fn(&str) -> Option<String>,
    module: &[String],
    name: &str,
    prefix: &str,
    out: &mut BTreeSet<String>,
    depth: usize,
) -> Result<(), String> {
    if depth > 8 {
        return Err(format!("{name}: pin structs nest deeper than 8"));
    }
    let s = find_struct(src, read, module, name)?;
    let Fields::Named(fields) = s.fields else { return Err(format!("{name}: not a struct with named fields")) };
    for f in fields.named {
        let attrs = serde_attrs(&f.attrs);
        if attrs.skip {
            continue;
        }
        let key = attrs.rename.unwrap_or_else(|| f.ident.as_ref().map(ToString::to_string).unwrap_or_default());
        let target = resolve(module, &f.ty);
        if attrs.flatten {
            let (m, n) = target.ok_or_else(|| format!("{name}.{key}: can't resolve the flattened type"))?;
            walk(src, read, &m, &n, prefix, out, depth + 1)?;
        } else if let Some((m, n)) = target.filter(|(_, n)| n.ends_with("Pins")) {
            walk(src, read, &m, &n, &format!("{prefix}{key}."), out, depth + 1)?;
        } else {
            out.insert(format!("{prefix}{key}"));
        }
    }
    Ok(())
}
