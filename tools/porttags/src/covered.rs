//! `porttags covered`: every covered census method of the working tree, one TSV line each:
//! `<census name>\t<tag as spelled>\t<file:line>\t<census calls>\t<systems>`, the site being the
//! first `/// port:` (else `/// inlines:`) line naming it. tools/vector-queue.py reads it.

use std::collections::BTreeMap;

use crate::progress::{Spelled, census_name};
use crate::tagline;
use crate::vectors::census_methods;

/// `(tag, line)` per method a `/// port:` or `/// inlines:` line of `src` names, port lines first.
pub fn sites(src: &str) -> Vec<(String, usize)> {
    let mut port = Vec::new();
    let mut inl = Vec::new();
    for (i, l) in src.lines().enumerate() {
        if let Some((tags, _)) = tagline::port_line(l).and_then(|(_, r)| tagline::split(r)) {
            port.extend(tags.into_iter().map(|t| (tagline::name(&t).to_owned(), i + 1)));
        } else if let Some(tags) = tagline::inlines_line(l) {
            inl.extend(tags.into_iter().map(|t| (tagline::name(&t).to_owned(), i + 1)));
        }
    }
    port.extend(inl);
    port
}

/// Census method → (tag as spelled, file:line).
type Sites<'a> = BTreeMap<&'a String, (String, String)>;

pub fn covered() -> Result<u8, String> {
    let census = census_methods()?;
    if census.is_empty() {
        return Err("no out/census/<build>.json".into());
    }
    let sp = Spelled::new(&census);
    let mut port: Sites = BTreeMap::new();
    let mut inl: Sites = BTreeMap::new();
    for p in tagline::files()? {
        let Ok(src) = std::fs::read_to_string(&p) else { continue };
        let is_port: Vec<bool> = src.lines().map(|l| tagline::port_line(l).is_some()).collect();
        for (tag, line) in sites(&src) {
            let into = if is_port[line - 1] { &mut port } else { &mut inl };
            for n in sp.census_of(&census_name(&tag)) {
                into.entry(n).or_insert_with(|| (tag.clone(), format!("{}:{line}", p.display())));
            }
        }
    }
    for (n, site) in inl {
        port.entry(n).or_insert(site);
    }
    for (n, (tag, site)) in &port {
        let c = &census[*n];
        let sys: Vec<&str> = c.systems.iter().map(String::as_str).collect();
        println!("{n}\t{tag}\t{site}\t{}\t{}", c.calls, if sys.is_empty() { "-".to_owned() } else { sys.join(",") });
    }
    eprintln!("porttags covered: {} covered census methods", port.len());
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_lines_before_inlines() {
        let src = "/// inlines: A.x, B.y\nfn f() {}\n/// port: C.z / W\nfn g() {}\n";
        let want = [("C.z", 3), ("C.W", 3), ("A.x", 1), ("B.y", 1)].map(|(t, l)| (t.to_owned(), l));
        assert_eq!(sites(src), want);
    }
}
