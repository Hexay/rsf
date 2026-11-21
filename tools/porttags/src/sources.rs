//! Every non-test `.rs` file under `tagline::ROOTS`, at a rev (one `git cat-file --batch`) or in
//! the working tree, for the whole-tree scans (`shared`, `dupes`).

use std::io::{Read, Write};
use std::process::{Command, Stdio};

use crate::{diff, select, tagline};

/// protogen output: huge and never tagged.
const SKIP: &str = "/src/generated/";

fn wanted(p: &str) -> bool {
    p.ends_with(".rs") && !select::is_test(p) && !p.contains(SKIP) && !p.split('/').any(|c| c == "target")
}

/// `(path, text)` of each wanted file at `rev`, or in the working tree with `None`.
pub fn rs_sources(rev: Option<&str>) -> Result<Vec<(String, String)>, String> {
    let Some(rev) = rev else {
        let paths = tagline::files()?.into_iter().map(|p| p.to_string_lossy().into_owned()).filter(|p| wanted(p));
        return Ok(paths.filter_map(|p| std::fs::read_to_string(&p).ok().map(|s| (p, s))).collect());
    };
    let mut args = vec!["ls-tree", "-r", "--name-only", rev, "--"];
    args.extend(tagline::ROOTS);
    let paths: Vec<String> = diff::git(&args)?.lines().filter(|p| wanted(p)).map(str::to_owned).collect();
    let texts = blobs(rev, &paths)?;
    Ok(paths.into_iter().zip(texts).filter_map(|(p, t)| Some((p, t?))).collect())
}

/// `rev:path` of each path, in order; `None` for a missing one.
fn blobs(rev: &str, paths: &[String]) -> Result<Vec<Option<String>>, String> {
    let mut child = Command::new("git")
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git cat-file: {e}"))?;
    let input: String = paths.iter().map(|p| format!("{rev}:{p}\n")).collect();
    let mut stdin = child.stdin.take().ok_or("git cat-file: no stdin")?;
    // written from a thread: the output fills its pipe long before the input is all sent
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let mut out = Vec::new();
    child.stdout.take().ok_or("git cat-file: no stdout")?.read_to_end(&mut out).map_err(|e| format!("git cat-file: {e}"))?;
    writer.join().map_err(|_| "git cat-file: writer panicked")?.map_err(|e| format!("git cat-file: {e}"))?;
    child.wait().map_err(|e| format!("git cat-file: {e}"))?;
    parse_batch(&out, paths.len())
}

/// `<sha> <type> <size>\n<bytes>\n` per object, `<name> missing\n` for an absent one.
pub fn parse_batch(out: &[u8], n: usize) -> Result<Vec<Option<String>>, String> {
    let (mut v, mut at) = (Vec::with_capacity(n), 0);
    while v.len() < n {
        let end = at + out[at..].iter().position(|&b| b == b'\n').ok_or("git cat-file: truncated header")?;
        let header = String::from_utf8_lossy(&out[at..end]);
        at = end + 1;
        if header.ends_with(" missing") {
            v.push(None);
            continue;
        }
        let size: usize = header.rsplit(' ').next().and_then(|s| s.parse().ok()).ok_or_else(|| format!("git cat-file: bad header {header}"))?;
        let body = out.get(at..at + size).ok_or("git cat-file: truncated body")?;
        v.push(Some(String::from_utf8_lossy(body).into_owned()));
        at += size + 1;
    }
    Ok(v)
}
