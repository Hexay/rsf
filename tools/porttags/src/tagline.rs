//! One method per `/// port:` line: rsre's ledger/queue and rsf-port read only a line's first
//! method, so `A / B`, `A, B`, `A + B`, `A and B` hid the rest. `porttags fix-multi` splits such
//! lines (a bare `B` after `T.A` means `T.B`); `porttags lint` rejects them. rsre's
//! `PortTags.MultiMethod` mirrors `split`.

use std::path::{Path, PathBuf};

use crate::lint::rs_files;

/// Trees whose `/// port:` lines are checked and fixed.
pub const ROOTS: &[&str] = &["crates", "tools"];

/// A tag as rsre's `TagLine` reads it (`[A-Za-z_][A-Za-z0-9_.+]*`, ending alphanumeric) plus a
/// touching `(hint)`; returns it and the rest.
fn token(s: &str) -> Option<(&str, &str)> {
    if !s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        return None;
    }
    let mut end = s.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+'))).unwrap_or(s.len());
    end = s[..end].trim_end_matches(['.', '+']).len();
    if s[end..].starts_with('(') {
        end += s[end..].find(')')? + 1;
    }
    Some(s.split_at(end))
}

pub fn name(tag: &str) -> &str {
    tag.split_once('(').map_or(tag, |(n, _)| n)
}

/// The next `<sep> Method` after a tag: `,`, `/`, `+`, `&` or `and`, then a capitalised tag not
/// followed by `'` or a backtick (prose such as `OnDied's`).
fn next(s: &str) -> Option<(&str, &str)> {
    let t = s.trim_start();
    let t = [",", "/", "+", "&"].iter().find_map(|p| t.strip_prefix(p)).or_else(|| t.strip_prefix("and ").filter(|_| t.len() < s.len()))?;
    let t = t.trim_start();
    if !t.starts_with(|c: char| c.is_ascii_uppercase()) {
        return None;
    }
    let (tok, rest) = token(t)?;
    if rest.starts_with(['\'', '`', '’']) {
        return None;
    }
    Some((tok, rest))
}

/// The methods of the text after `port:` and the note after them; `None` if it holds no tag.
pub fn split(rest: &str) -> Option<(Vec<String>, &str)> {
    let (first, mut r) = token(rest)?;
    let mut tags = vec![first.to_owned()];
    while let Some((tok, after)) = next(r) {
        let tag = if name(tok).contains('.') {
            tok.to_owned()
        } else {
            let Some((ty, _)) = tags.last().and_then(|p| name(p).rsplit_once('.')) else { break };
            format!("{ty}.{tok}")
        };
        tags.push(tag);
        r = after;
    }
    Some((tags, r))
}

/// `(indent, text after "port:")` of a `/// port:` line.
pub fn port_line(line: &str) -> Option<(&str, &str)> {
    let body = line.trim_start();
    let indent = &line[..line.len() - body.len()];
    Some((indent, body.strip_prefix("///")?.trim_start().strip_prefix("port:")?.trim_start()))
}

/// The methods of a `/// inlines: T.M, …` line: vanilla callees a port fn's body does itself
/// (rsf-port `doc_inlines`), ported though no fn carries their tag.
pub fn inlines_line(line: &str) -> Option<Vec<String>> {
    let rest = line.trim_start().strip_prefix("///")?.trim_start().strip_prefix("inlines:")?;
    Some(rest.split(',').map(|t| t.trim().trim_end_matches('.').to_owned()).filter(|t| !t.is_empty()).collect())
}

/// The methods of a `/// port:` line when it names more than one.
pub fn multi(line: &str) -> Option<Vec<String>> {
    let (tags, _) = split(port_line(line)?.1)?;
    (tags.len() > 1).then_some(tags)
}

pub fn files() -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for r in ROOTS {
        rs_files(Path::new(r), &mut out)?;
    }
    out.retain(|p| !p.components().any(|c| c.as_os_str() == "target"));
    out.sort();
    Ok(out)
}

/// `src` with each multi-method line split; the extra lines go below the first line's note
/// (its following non-blank, non-tag `///` lines). Returns the new text and the split count.
pub fn fix_src(src: &str) -> (String, usize) {
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let (mut out, mut pending, mut n) = (String::with_capacity(src.len()), Vec::new(), 0);
    for (i, l) in lines.iter().enumerate() {
        let tagged = port_line(l).and_then(|(ind, rest)| Some((ind, split(rest)?)));
        match tagged {
            Some((ind, (tags, note))) if tags.len() > 1 => {
                n += 1;
                out.push_str(&format!("{ind}/// port: {}{}", tags[0], note.trim_end()));
                out.push('\n');
                pending.extend(tags[1..].iter().map(|t| format!("{ind}/// port: {t}\n")));
            }
            _ => out.push_str(l),
        }
        let continues = lines.get(i + 1).is_some_and(|nl| {
            let b = nl.trim_start();
            b.starts_with("///") && !b[3..].trim().is_empty() && port_line(nl).is_none()
        });
        if !continues {
            out.extend(pending.drain(..));
        }
    }
    (out, n)
}

/// `porttags fix-multi`: rewrites every multi-method port line under `ROOTS`.
pub fn fix_multi() -> Result<u8, String> {
    let (mut lines, mut methods) = (0, 0);
    for f in files()? {
        let src = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        for (i, l) in src.lines().enumerate() {
            if let Some(tags) = multi(l) {
                println!("{}:{} {}", f.display(), i + 1, tags.join(" | "));
                methods += tags.len() - 1;
            }
        }
        let (out, n) = fix_src(&src);
        if n > 0 {
            std::fs::write(&f, out).map_err(|e| format!("{}: {e}", f.display()))?;
            lines += n;
        }
    }
    println!("porttags fix-multi: {lines} lines split, {methods} methods recovered");
    Ok(0)
}

/// Multi-method port lines under `ROOTS`, printed; returns their count.
pub fn check() -> Result<usize, String> {
    let mut n = 0;
    for f in files()? {
        let src = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        for (i, l) in src.lines().enumerate() {
            if let Some(tags) = multi(l) {
                println!("{}:{} names {} methods ({}): one `/// port:` line per method (`porttags fix-multi`)", f.display(), i + 1, tags.len(), tags.join(", "));
                n += 1;
            }
        }
    }
    Ok(n)
}
