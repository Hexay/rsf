//! rsf-unity changes for `select`: a line inside a `#[cover]` fn (its doc lines and attributes
//! included) selects that fn's tag, which the replay records through `rsf_vectors::cover`; any other
//! code change (a helper, an untagged port fn, an item, a `use` line) selects ALL.

use std::collections::BTreeSet;

use crate::diff::{self, Ranges};
use crate::fns;

pub const SRC: &str = "crates/rsf-unity/src/";

/// The `#[cover]` tags a change to `path` reaches; `Err` = select everything.
pub fn tags(path: &str, rev: Option<&str>, ranges: &Ranges, whole: bool) -> Result<BTreeSet<String>, String> {
    let src = diff::content(rev, path).ok_or_else(|| format!("{path}: unreadable at {rev:?}"))?;
    tags_in(path, &src, ranges, whole)
}

pub fn tags_in(path: &str, src: &str, ranges: &Ranges, whole: bool) -> Result<BTreeSet<String>, String> {
    let ff = fns::parse(src).map_err(|e| format!("{path}: unparsable: {e}"))?;
    let text: Vec<&str> = src.lines().collect();
    let all_lines = [(1, text.len())];
    let mut out = BTreeSet::new();
    for &(a, b) in if whole { &all_lines[..] } else { ranges } {
        for line in a..=b.min(text.len()) {
            let t = text[line - 1].trim();
            if ff.inert(line) || t.is_empty() || (t.starts_with("//") && !t.starts_with("/// port:")) {
                continue;
            }
            match ff.enclosing(line, |_| true).filter(|f| f.instrumented).and_then(|f| f.tag.as_deref()) {
                Some(tag) => out.insert(tag.to_owned()),
                None => return Err(format!("{path}:{line}: outside a #[cover] fn, no port coverage")),
            };
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::tags_in;

    const SRC: &str = "use a::b;\n\n/// port: Mathf.Lerp\n#[cover]\npub fn lerp(a: f32) -> f32 {\n    a\n}\n\nfn helper() -> f32 {\n    1.0\n}\n\n/// port: Mathf.Abs\npub fn abs(a: f32) -> f32 {\n    a\n}\n\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n";

    fn at(line: usize) -> Result<Vec<String>, String> {
        tags_in("x.rs", SRC, &vec![(line, line)], false).map(|t| t.into_iter().collect())
    }

    #[test]
    fn a_covered_fns_body_or_tag_selects_its_tag() {
        assert_eq!(at(6), Ok(vec!["Mathf.Lerp".to_owned()]), "body line");
        assert_eq!(at(3), Ok(vec!["Mathf.Lerp".to_owned()]), "port line");
        assert_eq!(at(4), Ok(vec!["Mathf.Lerp".to_owned()]), "#[cover] line");
        assert_eq!(at(20), Ok(vec![]), "a #[cfg(test)] line moves nothing");
    }

    #[test]
    fn anything_else_selects_all() {
        assert!(at(1).is_err(), "use line");
        assert!(at(10).is_err(), "untagged helper");
        assert!(at(15).is_err(), "a port fn without #[cover]");
        assert!(tags_in("x.rs", SRC, &vec![], true).is_err(), "a whole-file change");
    }
}
