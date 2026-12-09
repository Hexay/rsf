//! Census triage (docs/net/replay/REGRESS.md § Port progress). `data/census/unobservable.txt` lists
//! called methods with no server-side observable effect (analytics, EAC, rendering, editor,
//! logging), each with its reason from the code; `progress` reports them as their own column,
//! never as unported. `porttags unported` ranks what is left by call weight; `porttags unvectored`
//! lists the wired tags vanilla calls that no vector covers (docs/net/PROBES.md § Passive capture).

use std::collections::{BTreeMap, BTreeSet};

use crate::vectors::{Called, census_methods};
use crate::{coverage, progress, verified};

pub const UNOBSERVABLE: &str = "data/census/unobservable.txt";

/// `Type.Method  # reason` lines (blank and `#` lines skipped) → name → reason.
pub fn parse(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for (i, l) in text.lines().enumerate() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let Some((name, why)) = name_reason(l) else {
            return Err(format!("{UNOBSERVABLE}:{}: want `Type.Method  # reason`, got `{l}`", i + 1));
        };
        if out.insert(progress::census_name(name), why.to_owned()).is_some() {
            return Err(format!("{UNOBSERVABLE}:{}: {name} listed twice", i + 1));
        }
    }
    Ok(out)
}

fn name_reason(l: &str) -> Option<(&str, &str)> {
    // census names can hold `#` (wildcarded ordinals, `<M>d__#`), never whitespace
    let (name, rest) = l.split_once(char::is_whitespace)?;
    let why = rest.trim_start().strip_prefix('#')?.trim();
    (!why.is_empty()).then_some((name, why))
}

/// The list at the working tree; none = empty.
pub fn unobservable() -> Result<BTreeMap<String, String>, String> {
    match std::fs::read_to_string(UNOBSERVABLE) {
        Ok(t) => parse(&t),
        Err(_) => Ok(BTreeMap::new()),
    }
}

/// One line for `progress`: how many listed names are unported, tagged since, or not in the census.
pub fn summary(list: &BTreeMap<String, String>, census: &BTreeMap<String, Called>, covered: &BTreeSet<&String>) -> String {
    let tagged = list.keys().filter(|n| covered.contains(n)).count();
    let absent = list.keys().filter(|n| !census.contains_key(*n)).count();
    let unported = list.len() - tagged - absent;
    let calls: u64 = list.keys().filter(|n| !covered.contains(n)).filter_map(|n| census.get(n)).map(|c| c.calls).sum();
    format!("unobservable ({UNOBSERVABLE}): {} listed, {unported} unported ({calls} calls), {tagged} tagged anyway, {absent} not in the census", list.len())
}

/// `porttags unported [--rev REV] [--top N] [--md]`: census methods no tag covers, minus the
/// unobservable list, by calls.
pub fn unported(rev: &str, top: usize, md: bool) -> Result<u8, String> {
    let census = census_methods()?;
    let covered = progress::called(&progress::tags_at(rev)?, &census);
    let unobs = unobservable()?;
    let mut left: Vec<(&String, &Called)> = census.iter().filter(|(n, _)| !covered.contains(n) && !unobs.contains_key(*n)).collect();
    left.sort_by(|a, b| b.1.calls.cmp(&a.1.calls).then(a.0.cmp(b.0)));
    let total: u64 = left.iter().map(|(_, c)| c.calls).sum();
    let sys = |c: &Called| if c.systems.is_empty() { "-".to_owned() } else { c.systems.iter().cloned().collect::<Vec<_>>().join(",") };
    let sha = crate::diff::git(&["rev-parse", "--short", rev])?;
    let head = format!(
        "{} unported census methods at {rev} ({}), {} on {UNOBSERVABLE} not counted, {total} calls; top {}",
        left.len(),
        sha.trim(),
        unobs.len(),
        top.min(left.len())
    );
    if md {
        println!("# Top unported census methods\n\nGenerated: `porttags unported --top {top} --md` (tools/porttags/src/census.rs). {head}.");
        println!("System = the census' data/systems.toml system, `-` = none claims it (core types).\n");
        by_type(&left[..top.min(left.len())], total);
        println!("\n## By calls\n\n| # | calls | cum. % | method | system |\n|---|---|---|---|---|");
    } else {
        println!("# {head}");
    }
    let mut cum = 0;
    for (i, (n, c)) in left.iter().take(top).enumerate() {
        cum += c.calls;
        let share = 100.0 * cum as f64 / total.max(1) as f64;
        if md {
            println!("| {} | {} | {share:.1} | `{n}` | {} |", i + 1, c.calls, sys(c));
        } else {
            println!("{n}\t{}\t{share:.1}\t{}", c.calls, sys(c));
        }
    }
    Ok(0)
}

/// The declaring types of `rows`, most calls first: a wiring round's unit.
fn by_type(rows: &[(&String, &Called)], total: u64) {
    let mut by: BTreeMap<&str, (usize, u64, BTreeSet<&str>)> = BTreeMap::new();
    for (n, c) in rows {
        let e = by.entry(n.rsplit_once('.').map_or(n.as_str(), |(t, _)| t)).or_default();
        e.0 += 1;
        e.1 += c.calls;
        e.2.extend(c.systems.iter().map(String::as_str));
    }
    let mut v: Vec<_> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.1.cmp(&a.1.1).then(a.0.cmp(b.0)));
    println!("## By type\n\n| type | methods | calls | % of unported calls | system |\n|---|---|---|---|---|");
    for (t, (n, calls, s)) in v {
        let s = if s.is_empty() { "-".to_owned() } else { s.into_iter().collect::<Vec<_>>().join(",") };
        println!("| `{t}` | {n} | {calls} | {:.1} | {s} |", 100.0 * calls as f64 / total.max(1) as f64);
    }
}

/// `porttags unvectored [--rev REV] [--coverage …]`: covered census methods the coverage run hit
/// (wired) with no `data/vectors/**/<T.M>.jsonl`, by calls: `<tag>\t<calls>\t<systems>`, the tag
/// spelled as its `/// port:` line (`Outer+Inner.M`, what probe configs name).
pub fn unvectored(rev: &str, cov: Option<&str>) -> Result<u8, String> {
    let census = census_methods()?;
    let raw = progress::raw_tags_at(rev)?;
    let spelled: BTreeMap<String, &String> = raw.iter().map(|t| (progress::census_name(t), t)).collect();
    let tags = progress::census_names(raw.clone());
    let sp = progress::Spelled::new(&census);
    let by_tag = sp.spelled_by(&tags);
    let covered: BTreeSet<&String> = by_tag.keys().copied().collect();
    let hits = sp.canonical(progress::census_names(coverage::load(cov, rev)?.hits));
    let vectors = sp.canonical(progress::census_names(verified::vectors_at(rev)?));
    let mut out: Vec<(&String, &Called)> =
        covered.iter().filter(|n| hits.contains(**n) && !vectors.contains(**n)).map(|n| (*n, &census[*n])).collect();
    out.sort_by(|a, b| b.1.calls.cmp(&a.1.calls).then(a.0.cmp(b.0)));
    eprintln!("porttags unvectored: {} of {} covered census methods are wired (hit) with no vector", out.len(), covered.len());
    for (n, c) in out {
        let sys = if c.systems.is_empty() { "-".to_owned() } else { c.systems.iter().cloned().collect::<Vec<_>>().join(",") };
        let tag = by_tag.get(n).and_then(|t| spelled.get(*t));
        println!("{}\t{}\t{sys}", tag.map_or(n.as_str(), |s| s.as_str()), c.calls);
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_lines_need_a_reason() -> Result<(), String> {
        let ok = parse("# head\n\nMapUploader.UploadMap  # HTTP upload\nA+B.C # nested\n")?;
        assert_eq!(ok.get("MapUploader.UploadMap").map(String::as_str), Some("HTTP upload"));
        assert!(ok.contains_key("A.B.C"));
        let hashed = parse("A.<Loop>d__#.get_Current  # iterator\n")?;
        assert_eq!(hashed.get("A.<Loop>d__#.get_Current").map(String::as_str), Some("iterator"));
        assert!(parse("X.Y\n").is_err());
        assert!(parse("X.Y  #  \n").is_err());
        assert!(parse("X.Y # a\nX.Y # b\n").is_err());
        Ok(())
    }

    #[test]
    fn summary_splits_listed_names() -> Result<(), String> {
        let c = |n: u64| Called { calls: n, systems: BTreeSet::new() };
        let census: BTreeMap<String, Called> = [("A.a", c(5)), ("A.b", c(7))].into_iter().map(|(n, c)| (n.to_owned(), c)).collect();
        let list = parse("A.a # x\nA.b # y\nA.gone # z\n")?;
        let b = "A.b".to_owned();
        let covered = BTreeSet::from([&b]);
        assert_eq!(summary(&list, &census, &covered), format!("unobservable ({UNOBSERVABLE}): 3 listed, 1 unported (5 calls), 1 tagged anyway, 1 not in the census"));
        Ok(())
    }
}
