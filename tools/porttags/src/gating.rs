//! Workspace `.rs` files the replay build never compiles: a `mod` on the file's chain from the
//! crate's `src/lib.rs` (or the file itself, `#![cfg]`) is cfg'd off under the features
//! `cargo tree` resolves for that crate over `BUILT_WITH` (see there). Unproven (a `#[path]`, an
//! inline or missing `mod`, a cfg on anything but `feature`/`test`) counts as compiled.

use std::collections::{BTreeSet, HashMap};
use std::process::Command;

use syn::punctuated::Punctuated;
use syn::{Attribute, Item, Meta, Token};

/// Enabled features per workspace crate dir (`crates/rsf-server/`) in replay's build.
#[derive(Default)]
pub struct Features(pub HashMap<String, BTreeSet<String>>);

/// Gotcha: cargo unifies features across packages built together, so this is the union of every
/// `-p` set that builds a replay binary the gate or an A/B runs. Mirrors tools/fixgate.sh (`run build`,
/// replay+botfarm+porttags), tools/merge-verify.sh (replay+botfarm), tools/merge-wave.sh and
/// tools/replay-at.sh (replay alone); a package added to any of those belongs here.
const BUILT_WITH: &[&str] = &["-p", "replay", "-p", "botfarm", "-p", "porttags"];

pub fn replay_features() -> Result<Features, String> {
    let root = crate::diff::git(&["rev-parse", "--show-toplevel"])?.trim().to_owned() + "/";
    let out = Command::new("cargo")
        .arg("tree")
        .args(BUILT_WITH)
        .args(["-e", "normal,build", "--prefix", "none", "-f", "{p}|{f}", "--offline"])
        .output()
        .map_err(|e| format!("cargo tree: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo tree: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(parse_tree(&String::from_utf8_lossy(&out.stdout), &root))
}

/// `name v0.1.0 (/abs/dir)|f1,f2[ (*)]` lines; a crate seen twice (build and normal) gets the union.
fn parse_tree(text: &str, root: &str) -> Features {
    let mut f = Features::default();
    for line in text.lines() {
        let Some((pkg, feats)) = line.split_once('|') else { continue };
        let Some(dir) = pkg.rsplit_once(" (").and_then(|(_, d)| d.strip_suffix(')')).and_then(|d| d.strip_prefix(root)) else { continue };
        let set = f.0.entry(format!("{dir}/")).or_default();
        set.extend(feats.trim_end_matches(" (*)").split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned));
    }
    f
}

/// Why replay never compiles `path` (`read` = its tree's file contents), or `None` when unproven.
pub fn unbuilt(feats: &Features, path: &str, read: impl Fn(&str) -> Option<String>) -> Option<String> {
    let (dir, on) = feats.0.iter().find(|(d, _)| path.starts_with(d.as_str()))?;
    let rel = path.strip_prefix(dir.as_str())?.strip_prefix("src/")?.strip_suffix(".rs")?;
    let mut segs: Vec<&str> = rel.split('/').collect();
    if segs.last() == Some(&"mod") {
        segs.pop();
    }
    if segs.is_empty() || segs == ["lib"] || segs == ["main"] || segs.first() == Some(&"bin") {
        return None;
    }
    let crate_name = dir.trim_end_matches('/');
    let off = |attrs: &[Attribute]| attrs.iter().filter_map(|a| cfg_off(a, on)).next();
    let mut file = syn::parse_file(&read(&format!("{dir}src/lib.rs"))?).ok()?;
    for (i, seg) in segs.iter().enumerate() {
        if let Some(c) = off(&file.attrs) {
            return Some(format!("{path}: its module file is #![cfg({c})], off in replay's {crate_name}"));
        }
        let decls: Vec<&syn::ItemMod> =
            file.items.iter().filter_map(|it| if let Item::Mod(m) = it { Some(m) } else { None }).filter(|m| m.ident == seg).collect();
        if decls.is_empty() || decls.iter().any(|m| m.content.is_some() || m.attrs.iter().any(|a| a.path().is_ident("path"))) {
            return None;
        }
        let gates: Vec<String> = decls.iter().filter_map(|m| off(&m.attrs)).collect();
        if gates.len() == decls.len() {
            return Some(format!("{path}: `mod {}` is cfg({}), off in replay's {crate_name}", segs[..=i].join("::"), gates[0]));
        }
        let stem = format!("{dir}src/{}", segs[..=i].join("/"));
        let src = read(&format!("{stem}.rs")).or_else(|| read(&format!("{stem}/mod.rs")))?;
        file = syn::parse_file(&src).ok()?;
    }
    off(&file.attrs).map(|c| format!("{path}: #![cfg({c})], off in replay's {crate_name}"))
}

/// A `cfg(…)` attribute that is false under `on`: its predicate's text.
fn cfg_off(a: &Attribute, on: &BTreeSet<String>) -> Option<String> {
    if !a.path().is_ident("cfg") {
        return None;
    }
    let m: Meta = a.parse_args().ok()?;
    (eval(&m, on) == Some(false)).then(|| a.meta.require_list().map(|l| l.tokens.to_string()).unwrap_or_default())
}

/// `feature = "x"` and `test` (never set in replay's build) decide; anything else is unknown.
fn eval(m: &Meta, on: &BTreeSet<String>) -> Option<bool> {
    match m {
        Meta::Path(p) if p.is_ident("test") => Some(false),
        Meta::NameValue(nv) if nv.path.is_ident("feature") => match &nv.value {
            syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) => Some(on.contains(&s.value())),
            _ => None,
        },
        Meta::List(l) => {
            let args: Vec<Option<bool>> =
                l.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated).ok()?.iter().map(|a| eval(a, on)).collect();
            if l.path.is_ident("all") {
                if args.contains(&Some(false)) { Some(false) } else if args.iter().all(|a| *a == Some(true)) { Some(true) } else { None }
            } else if l.path.is_ident("any") {
                if args.contains(&Some(true)) { Some(true) } else if args.iter().all(|a| *a == Some(false)) { Some(false) } else { None }
            } else if l.path.is_ident("not") && args.len() == 1 {
                args[0].map(|b| !b)
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feats(on: &[&str]) -> Features {
        Features(HashMap::from([("crates/k/".to_owned(), on.iter().map(|s| (*s).to_owned()).collect())]))
    }

    fn tree(files: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = files.iter().map(|(p, s)| (format!("crates/k/src/{p}"), (*s).to_owned())).collect();
        move |p: &str| m.get(p).cloned()
    }

    const LIB: &str = "#[cfg(feature = \"emit\")]\npub mod emit;\npub mod plain;\n";

    #[test]
    fn a_file_behind_an_off_feature_is_unbuilt() {
        let read = tree(&[("lib.rs", LIB), ("emit/mod.rs", "pub mod bind;\n"), ("emit/bind.rs", "")]);
        assert!(unbuilt(&feats(&[]), "crates/k/src/emit/bind.rs", &read).is_some_and(|r| r.contains("mod emit")));
        assert!(unbuilt(&feats(&[]), "crates/k/src/emit/mod.rs", &read).is_some());
        assert!(unbuilt(&feats(&["emit"]), "crates/k/src/emit/bind.rs", &read).is_none(), "feature on: compiled");
    }

    #[test]
    fn an_ungated_file_is_built_even_when_it_uses_the_feature() {
        let read = tree(&[("lib.rs", LIB), ("plain.rs", "#[cfg(feature = \"emit\")]\nfn f() {}\nfn g() {}\n")]);
        assert!(unbuilt(&feats(&[]), "crates/k/src/plain.rs", &read).is_none());
    }

    #[test]
    fn unprovable_gating_counts_as_built() {
        let path = tree(&[("lib.rs", "#[cfg(feature = \"emit\")]\n#[path = \"x.rs\"]\nmod emit;\n")]);
        assert!(unbuilt(&feats(&[]), "crates/k/src/emit.rs", &path).is_none(), "#[path]");
        let other = tree(&[("lib.rs", "#[cfg(unix)]\nmod emit;\n"), ("emit.rs", "")]);
        assert!(unbuilt(&feats(&[]), "crates/k/src/emit.rs", &other).is_none(), "non-feature cfg");
        let twice = tree(&[("lib.rs", "#[cfg(feature = \"emit\")]\nmod emit;\n#[cfg(not(feature = \"emit\"))]\nmod emit;\n"), ("emit.rs", "")]);
        assert!(unbuilt(&feats(&[]), "crates/k/src/emit.rs", &twice).is_none(), "an ungated twin");
        assert!(unbuilt(&feats(&[]), "crates/k/src/missing.rs", tree(&[("lib.rs", LIB)])).is_none(), "no mod line");
        assert!(unbuilt(&feats(&[]), "crates/other/src/emit.rs", tree(&[])).is_none(), "not a replay crate");
    }

    #[test]
    fn inner_cfg_and_combinators() {
        let read = tree(&[("lib.rs", "pub mod a;\n#[cfg(all(feature = \"emit\", unix))]\nmod b;\n"), ("a.rs", "#![cfg(feature = \"emit\")]\n"), ("b.rs", "")]);
        assert!(unbuilt(&feats(&[]), "crates/k/src/a.rs", &read).is_some(), "#![cfg] on the file");
        assert!(unbuilt(&feats(&[]), "crates/k/src/b.rs", &read).is_some(), "all() with an off feature");
    }

    #[test]
    fn cargo_tree_lines_parse_to_dirs_and_features() {
        let f = parse_tree("rsf-raknet v0.1.0 (/w/crates/rsf-raknet)|default,tokio (*)\nrsf-server v0.1.0 (/w/crates/rsf-server)|\nserde v1 |std\n", "/w/");
        assert_eq!(f.0["crates/rsf-raknet/"], BTreeSet::from(["default".to_owned(), "tokio".to_owned()]));
        assert!(f.0["crates/rsf-server/"].is_empty() && f.0.len() == 2);
    }

    #[test]
    fn a_feature_only_botfarm_enables_counts_as_on() {
        let text = "replay v0.1.0 (/w/tools/replay)|\nk v0.1.0 (/w/crates/k)|\n\nbotfarm v0.1.0 (/w/tools/botfarm)|\nk v0.1.0 (/w/crates/k)|emit\n";
        let f = parse_tree(text, "/w/");
        let read = tree(&[("lib.rs", LIB), ("emit.rs", "")]);
        assert!(unbuilt(&f, "crates/k/src/emit.rs", &read).is_none(), "botfarm's emit is unified into the gate build");
    }
}
