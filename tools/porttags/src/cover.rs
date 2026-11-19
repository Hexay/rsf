//! The coverage tags a call of each fn records, as `coverage.json` lists them: rsf-server's
//! `#[hit]`/`#[port]` port fns (all of them once linted, [`FnItem::hit_tag`]), any crate's
//! `#[rsf_port::track]` fns (`rsf_cover`: the port tag, else `module_path!()::ident`), and rsf-io's
//! `traced` names (`rsf_io::cover`).

use crate::fns::{self, FileFns, FnItem};

/// `crates/rsf-server/src/gather/pins.rs` → `rsf_server::gather::pins`, as `module_path!()`
/// spells it (the package name is the crate name; `lib.rs`/`main.rs` are the crate root).
pub fn module_path(path: &str) -> String {
    let (pkg, rest) = path.split_once("/src/").unwrap_or((path, ""));
    let krate = pkg.rsplit('/').next().unwrap_or(pkg).replace('-', "_");
    let rest = rest.strip_suffix(".rs").unwrap_or(rest);
    let rest = rest.strip_suffix("/mod").unwrap_or(rest);
    let mut out = krate;
    for seg in rest.split('/').filter(|s| !s.is_empty() && !(rest == "lib" || rest == "main")) {
        out.push_str("::");
        out.push_str(seg);
    }
    out
}

/// The tag `#[track]` gives `f` in `path`.
pub fn track_tag(path: &str, f: &FnItem) -> String {
    f.tag.clone().unwrap_or_else(|| {
        let mut m = module_path(path);
        f.mods.iter().for_each(|s| m.push_str(&format!("::{s}")));
        format!("{m}::{}", f.ident)
    })
}

/// [`fns::parse`] with each fn's `cover`.
pub fn parse_at(path: &str, src: &str) -> Result<FileFns, String> {
    let mut ff = fns::parse(src)?;
    let server = path.starts_with(crate::lint::SRC);
    let io = path.starts_with(crate::io::CRATE);
    let text: Vec<&str> = src.lines().collect();
    for f in &mut ff.fns {
        let mut cover: Vec<String> = Vec::new();
        if f.tracked {
            cover.push(track_tag(path, f));
        } else if let Some(t) = if server { f.hit_tag() } else { f.tag.as_deref().filter(|_| f.instrumented) } {
            cover.push(t.to_owned());
        }
        if io {
            let body = text.get(f.lines.0 - 1..f.lines.1.min(text.len())).unwrap_or_default().join("\n");
            cover.extend(crate::io::traced_names(&body));
        }
        f.cover = cover;
    }
    Ok(ff)
}
