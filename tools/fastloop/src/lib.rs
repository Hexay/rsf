//! tools/fn-check.sh's source side (docs/net/FN-CHECK.md): the publicized copy a prebuilt rsf-server is
//! compiled from, and the overlay crate that holds an edit's changed fns.

pub mod modmap;
pub mod overlay;
pub mod publicize;

use std::path::{Path, PathBuf};

/// Every `.rs` file under `dir`, sorted.
pub fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut all: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    all.sort();
    for p in all {
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Where a signature starts in its file: after the attributes and the visibility.
pub(crate) fn sig_at(s: &syn::Signature) -> usize {
    let first = s.constness.map(|c| c.span).or(s.asyncness.map(|a| a.span)).or(s.unsafety.map(|u| u.span)).or(s.abi.as_ref().map(|a| a.extern_token.span));
    first.unwrap_or(s.fn_token.span).byte_range().start
}
