//! The replay's `--k v` argument parsing, shared by most subcommands.

pub(crate) type Flags = Vec<(String, String)>;

/// `--k v` pairs and positionals; `switches` take no value.
pub(crate) fn parse_flags(args: &[String], switches: &[&str]) -> Result<(Vec<String>, Flags), String> {
    let (mut pos, mut flags) = (Vec::new(), Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.strip_prefix("--").or_else(|| a.strip_prefix('-')) {
            Some(k) if switches.contains(&k) => flags.push((k.to_owned(), String::new())),
            Some(k) => flags.push((k.to_owned(), it.next().ok_or(format!("{a} needs a value"))?.clone())),
            None => pos.push(a.clone()),
        }
    }
    Ok((pos, flags))
}

pub(crate) fn flag<'a>(flags: &'a [(String, String)], k: &str) -> Option<&'a str> {
    flags.iter().rev().find(|f| f.0 == k).map(|f| f.1.as_str())
}
