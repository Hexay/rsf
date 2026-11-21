//! `porttags progress`: how much of what vanilla calls (the census) a branch's `/// port:` tags
//! cover, step by step over its first-parent history, which merges moved it, and what is left per
//! system (docs/net/replay/REGRESS.md § Port progress).

use std::collections::{BTreeMap, BTreeSet};

use crate::vectors::Called;
use crate::{diff, tagline, vectors};

pub struct Opts<'a> {
    pub rev: &'a str,
    /// Anything `git log --since` takes.
    pub since: &'a str,
    pub step_h: u64,
    pub merges: bool,
    pub top: usize,
}

struct Commit {
    sha: String,
    time: u64,
    subject: String,
}

pub fn progress(o: &Opts) -> Result<u8, String> {
    let census = vectors::census_methods()?;
    if census.is_empty() {
        return Err("no out/census/<build>.json: run `rsre census` (tools/rsre/README.md § census)".into());
    }
    let total: u64 = census.values().map(|c| c.calls).sum();
    let log = diff::git(&["log", "--first-parent", "--format=%H %ct %s", &format!("--since={}", o.since), o.rev])?;
    let commits: Vec<Commit> = log.lines().rev().filter_map(parse_commit).collect();
    let Some(first) = commits.first() else { return Err(format!("no commits on {} since {}", o.rev, o.since)) };

    let mut prev = called(&tags_at(&format!("{}^1", first.sha))?, &census);
    println!("census: {} called methods, {} calls", census.len(), total);
    println!("{:<11}  {:>6}  {:>16}  {:>8}  {:>7}  merges", "until (UTC)", "tags", "called covered", "weighted", "+called");
    let step = o.step_h.max(1) * 3600;
    let mut last_tags = BTreeSet::new();
    for bucket in commits.chunk_by(|a, b| a.time / step == b.time / step) {
        let tip = &bucket[bucket.len() - 1];
        let tags = tags_at(&tip.sha)?;
        let now = called(&tags, &census);
        let weight: u64 = now.iter().map(|t| census[*t].calls).sum();
        println!(
            "{:<11}  {:>6}  {:>6} {:>8.1}%  {:>7.2}%  {:>7}  {}",
            utc((tip.time / step + 1) * step),
            tags.len(),
            now.len(),
            100.0 * now.len() as f64 / census.len() as f64,
            100.0 * weight as f64 / total as f64,
            now.difference(&prev).count(),
            bucket.iter().filter(|c| branch(&c.subject).is_some()).count(),
        );
        prev = now;
        last_tags = tags;
    }
    if o.merges {
        merge_yield(&commits, &census)?;
    }
    remaining(&last_tags, &census, o.top);
    Ok(0)
}

fn parse_commit(line: &str) -> Option<Commit> {
    let mut it = line.splitn(3, ' ');
    let sha = it.next()?.to_owned();
    let time = it.next()?.parse().ok()?;
    Some(Commit { sha, time, subject: it.next().unwrap_or("").to_owned() })
}

/// The fix branch a merge subject names, without `fix-`.
fn branch(subject: &str) -> Option<&str> {
    let at = subject.find("origin/fix-")? + "origin/fix-".len();
    let rest = &subject[at..];
    Some(&rest[..rest.find(['\'', ' ']).unwrap_or(rest.len())])
}

/// Every method a `/// port:` line among `lines` names.
fn line_tags<'a>(lines: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    lines.filter_map(tagline::port_line).filter_map(|(_, rest)| tagline::split(rest)).flat_map(|(t, _)| t).collect()
}

fn tags_at(rev: &str) -> Result<BTreeSet<String>, String> {
    let mut args = vec!["grep", "-h", "-E", r"///\s*port:", rev, "--"];
    args.extend(tagline::ROOTS);
    Ok(line_tags(diff::git(&args)?.lines()))
}

fn called<'a>(tags: &BTreeSet<String>, census: &'a BTreeMap<String, Called>) -> BTreeSet<&'a String> {
    census.keys().filter(|n| tags.contains(*n)).collect()
}

/// Per first-parent commit: tags it adds, how many of them vanilla calls, added lines.
fn merge_yield(commits: &[Commit], census: &BTreeMap<String, Called>) -> Result<(), String> {
    println!("\n{:<11}  {:<28} {:>5} {:>7} {:>6}", "at (UTC)", "branch", "+tags", "+called", "+lines");
    let (mut n, mut none, mut sum) = (0, 0, 0);
    for c in commits {
        let Some(b) = branch(&c.subject) else { continue };
        let mut args = vec!["diff", "-U0", &*format!("{}^1", c.sha), &c.sha, "--"].into_iter().map(str::to_owned).collect::<Vec<_>>();
        args.extend(tagline::ROOTS.iter().map(|r| r.to_string()));
        let d = diff::git(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
        let side = |s: char| d.lines().filter(move |l| l.starts_with(s) && !l.starts_with("+++") && !l.starts_with("---")).map(|l| &l[1..]);
        let new: BTreeSet<String> = line_tags(side('+')).difference(&line_tags(side('-'))).cloned().collect();
        let hits = new.iter().filter(|t| census.contains_key(*t)).count();
        println!("{:<11}  {:<28} {:>5} {:>7} {:>6}", utc(c.time), b, new.len(), hits, side('+').count());
        n += 1;
        none += usize::from(hits == 0);
        sum += hits;
    }
    println!("{n} merges, {none} tag no called method, {sum} called methods newly tagged");
    Ok(())
}

/// Called methods without a tag, per system (`(none)` = no system claims it), most first.
fn remaining(tags: &BTreeSet<String>, census: &BTreeMap<String, Called>, top: usize) {
    let none = BTreeSet::from(["(none)".to_owned()]);
    let mut by: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (name, c) in census {
        for s in if c.systems.is_empty() { &none } else { &c.systems } {
            let e = by.entry(s).or_default();
            e.0 += 1;
            e.1 += usize::from(!tags.contains(name));
        }
    }
    let mut rows: Vec<_> = by.into_iter().collect();
    rows.sort_by_key(|(_, (_, left))| std::cmp::Reverse(*left));
    println!("\n{:<16} {:>7} {:>9}", "system", "called", "untagged");
    for (s, (n, left)) in rows.into_iter().take(top) {
        println!("{s:<16} {n:>7} {left:>9}");
    }
}

/// `MM-DD HH:MM` of a unix time, UTC.
fn utc(t: u64) -> String {
    let (days, secs) = (t / 86_400, t % 86_400);
    // civil-from-days (Howard Hinnant)
    let z = days as i64 + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    format!("{m:02}-{d:02} {:02}:{:02}", secs / 3600, secs % 3600 / 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formats() {
        assert_eq!(utc(0), "01-01 00:00");
        assert_eq!(utc(1_795_255_200), "11-21 10:00");
    }

    #[test]
    fn branch_from_merge_subject() {
        assert_eq!(branch("Merge remote-tracking branch 'origin/fix-npc68-pin' into ballista"), Some("npc68-pin"));
        assert_eq!(branch("regress: ratchet after merge wave"), None);
    }

    #[test]
    fn tags_of_lines() {
        let t = line_tags(["    /// port: BaseEntity.HasFlag", "/// port: A.B / C", "// port: X.Y"].into_iter());
        assert_eq!(t, BTreeSet::from(["A.B".to_owned(), "A.C".to_owned(), "BaseEntity.HasFlag".to_owned()]));
    }
}
