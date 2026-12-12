//! `porttags progress`: how much of what vanilla calls (the census) a branch's `/// port:` tags
//! cover, step by step over its first-parent history, which merges moved it, and what is left per
//! system, split into covered and verified (verified.rs; docs/net/replay/REGRESS.md § Port progress).

use std::collections::{BTreeMap, BTreeSet};

use crate::vectors::Called;
use crate::{census, coverage, diff, passing, shared, tagline, vectors, verified};

pub struct Opts<'a> {
    pub rev: &'a str,
    /// Anything `git log --since` takes.
    pub since: &'a str,
    pub step_h: u64,
    pub merges: bool,
    pub top: usize,
    /// Only the per-system table, at `rev`.
    pub systems: bool,
    /// `--coverage`; `None` = the rev's merge wave (coverage.rs).
    pub coverage: Option<&'a str>,
    /// `--status` / `--emit-status`: per-fn vector status files (passing.rs); default the wave baseline.
    pub status: Option<&'a str>,
    pub emit_status: Option<&'a str>,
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
    println!("census: {} called methods, {} calls", census.len(), total);
    let raw = verified::oracle_at(o.rev);
    let proven = canonical(census_names(raw.clone()), &census);
    let called_proven = census.keys().filter(|n| proven.contains(*n)).count();
    println!("oracle-proven at {}: {} fns, {called_proven} called ({})", o.rev, raw.len(), verified::ORACLE_PROVEN);
    let unobs = census::unobservable()?;
    if o.systems {
        let tags = tags_at(o.rev)?;
        let (covered, with_vectors) = proof(&tags, &census, o.rev, Some(o.coverage))?;
        let ver = passing_verified(o, &census, &proven)?;
        println!(
            "{}: covered {}, verified {} ({:.1}%), with vectors {}",
            o.rev,
            covered.len(),
            ver.len(),
            pct(ver.len(), census.len()),
            with_vectors.len()
        );
        println!("{}", census::summary(&unobs, &census, &covered));
        verified::print_systems(&verified::systems(&census, &covered, &ver, &unobs), usize::MAX);
        return Ok(0);
    }
    let log = diff::git(&["log", "--first-parent", "--format=%H %ct %s", &format!("--since={}", o.since), o.rev])?;
    let commits: Vec<Commit> = log.lines().rev().filter_map(parse_commit).collect();
    let Some(first) = commits.first() else { return Err(format!("no commits on {} since {}", o.rev, o.since)) };

    let mut prev = called(&tags_at(&format!("{}^1", first.sha))?, &census);
    let weighted = |s: &BTreeSet<&String>| pct_w(s.iter().map(|t| census[*t].calls).sum(), total);
    println!(
        "{:<11}  {:>6}  {:>16}  {:>8}  {:>15}  {:>8}  {:>11}  {:>7}  merges",
        "until (UTC)", "tags", "called covered", "weighted", "verified", "w.verif", "TODO(exact)", "+called"
    );
    let step = o.step_h.max(1) * 3600;
    let buckets: Vec<&[Commit]> = commits.chunk_by(|a, b| a.time / step == b.time / step).collect();
    let (mut last_covered, mut last_ver) = (BTreeSet::new(), BTreeSet::new());
    for (i, bucket) in buckets.iter().enumerate() {
        let tip = &bucket[bucket.len() - 1];
        let last = i + 1 == buckets.len();
        let tags = tags_at(&tip.sha)?;
        let (now, ver) = proof(&tags, &census, &tip.sha, last.then_some(o.coverage))?;
        println!(
            "{:<11}  {:>6}  {:>6} {:>8.1}%  {:>7.2}%  {:>6} {:>6.1}%{}  {:>7.2}%  {:>11}  {:>7}  {}",
            utc((tip.time / step + 1) * step),
            tags.len(),
            now.len(),
            pct(now.len(), census.len()),
            weighted(&now),
            ver.len(),
            pct(ver.len(), census.len()),
            if last { "*" } else { " " },
            weighted(&ver),
            verified::todo_exact_at(&tip.sha)?,
            now.difference(&prev).count(),
            bucket.iter().filter(|c| branch(&c.subject).is_some()).count(),
        );
        prev = now.clone();
        if last {
            (last_covered, last_ver) = (now, ver);
        }
    }
    println!("* with vectors: a vector file or oracle-proven at the rev; the last row also counts the coverage run named above, except shared fns' tags");
    let ver = passing_verified(o, &census, &proven)?;
    println!("{}: verified {} ({:.1}%), with vectors {}", o.rev, ver.len(), pct(ver.len(), census.len()), last_ver.len());
    if o.merges {
        merge_yield(&commits, &census)?;
    }
    println!("{}", census::summary(&unobs, &census, &last_covered));
    verified::print_systems(&verified::systems(&census, &last_covered, &ver, &unobs), o.top);
    Ok(0)
}

/// Census methods verified at `o.rev` (passing.rs): all-pass vectors of the body that runs, or oracle-proven.
fn passing_verified<'a>(o: &Opts, census: &'a BTreeMap<String, Called>, proven: &BTreeSet<String>) -> Result<BTreeSet<&'a String>, String> {
    let status = match o.status {
        Some(p) => Some(std::path::PathBuf::from(p)),
        None => passing::baseline(o.rev),
    };
    let Some(status) = status else {
        println!("verified: no status for {} (--status, or out/vectors-baseline/<sha>.json): oracle-proven only", o.rev);
        return Ok(census.keys().filter(|n| proven.contains(*n)).collect());
    };
    let emit = o.emit_status.map(std::path::PathBuf::from).or_else(|| Some(status.with_extension("emit.json")).filter(|p| p.exists()));
    let hand = passing::load(&status)?;
    let emit_v = emit.as_deref().map(passing::load).transpose()?;
    let note = if passing::lacks_proving(&hand) { " (written before `proving`: every pass counts as paired)" } else { "" };
    println!("verified from {}{note}{}", status.display(), emit.as_ref().map_or(String::new(), |e| format!(" + emit {}", e.display())));
    let by = canonical(census_names(passing::by_status(&hand, emit_v.as_ref())), census);
    Ok(census.keys().filter(|n| by.contains(*n) || proven.contains(*n)).collect())
}

/// Covered called methods at `rev` and the verified ones; `Some(coverage)` adds that run's hits
/// (coverage.rs) except those of shared fns' tags (shared.rs) and prints what they would have added.
pub fn proof<'a>(
    tags: &BTreeSet<String>,
    census: &'a BTreeMap<String, Called>,
    rev: &str,
    coverage: Option<Option<&str>>,
) -> Result<(BTreeSet<&'a String>, BTreeSet<&'a String>), String> {
    let mut evidence = verified::vectors_at(rev)?;
    evidence.extend(verified::oracle_at(rev));
    let vectors = canonical(census_names(evidence), census);
    let covered = called(tags, census);
    let Some(arg) = coverage else {
        return Ok((covered.clone(), verified::verified(&covered, &vectors)));
    };
    let cov = coverage::load(arg, rev)?;
    println!("coverage: {}", cov.from);
    let hits = canonical(census_names(cov.hits), census);
    let suspect = canonical(census_names(shared::suspect_tags(Some(rev))?), census);
    let honest: BTreeSet<String> = vectors.iter().chain(hits.difference(&suspect)).cloned().collect();
    let ver = verified::verified(&covered, &honest);
    let all = verified::verified(&covered, &vectors.union(&hits).cloned().collect());
    println!("{rev}: verified {} counting shared fns' coverage hits, {} without (`porttags shared`)", all.len(), ver.len());
    Ok((covered, ver))
}

fn pct(n: usize, of: usize) -> f64 {
    100.0 * n as f64 / of as f64
}

fn pct_w(n: u64, of: u64) -> f64 {
    100.0 * n as f64 / of as f64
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

/// Every method a `/// port:` line among `lines` names, as the tag spells it (`Outer+Inner.M`).
fn raw_line_tags<'a>(lines: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    // census names carry no overload hint: `A.B(Int32)` counts as `A.B`
    lines
        .filter_map(tagline::port_line)
        .filter_map(|(_, rest)| tagline::split(rest))
        .flat_map(|(t, _)| t)
        .map(|t| tagline::name(&t).to_owned())
        .collect()
}

fn line_tags<'a>(lines: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    census_names(raw_line_tags(lines))
}

/// Tags, vectors and hits spell a nested type `Outer+Inner.M`; the census spells it `Outer.Inner.M`.
pub fn census_name(t: &str) -> String {
    t.replace('+', ".")
}

pub fn census_names(s: BTreeSet<String>) -> BTreeSet<String> {
    s.iter().map(|t| census_name(t)).collect()
}

/// The tags at `rev` as their `/// port:` lines spell them.
pub fn raw_tags_at(rev: &str) -> Result<BTreeSet<String>, String> {
    let mut args = vec!["grep", "-h", "-E", r"///\s*port:", rev, "--"];
    args.extend(tagline::ROOTS);
    Ok(raw_line_tags(diff::git(&args)?.lines()))
}

/// The ported methods at `rev`: its tags and its `/// inlines:` callees.
pub fn tags_at(rev: &str) -> Result<BTreeSet<String>, String> {
    let mut args = vec!["grep", "-h", "-E", r"///\s*inlines:", rev, "--"];
    args.extend(tagline::ROOTS);
    // git grep exits 1 on no match
    let inlined = diff::git(&args).unwrap_or_default();
    let mut tags = raw_tags_at(rev)?;
    tags.extend(inlined.lines().filter_map(tagline::inlines_line).flatten());
    Ok(census_names(tags))
}

/// The spellings a tag may give census method `n` (`NS.T.get_P`), each with whether it drops a
/// namespace: the full type or the type without leading namespaces (`T.get_P`), the member or a
/// property accessor's property (`T.P`). rsre's TagResolver resolves the same spellings.
fn spellings(n: &str) -> Vec<(String, bool)> {
    let Some((ty, m)) = n.rsplit_once('.') else { return vec![(n.to_owned(), false)] };
    let mut members = vec![m];
    members.extend(m.strip_prefix("get_").or_else(|| m.strip_prefix("set_")));
    let mut types = vec![(ty, false)];
    types.extend(ty.match_indices('.').map(|(i, _)| (&ty[i + 1..], true)));
    types.iter().flat_map(|&(t, short)| members.iter().map(move |m| (format!("{t}.{m}"), short))).collect()
}

/// Census methods by spelling; a namespace-dropped spelling names a method only when no other
/// census method shares it (`Item.amount` must not count `ProtoBuf.Item.get_amount`).
pub struct Spelled<'a>(BTreeMap<String, Vec<(&'a String, bool)>>);

impl<'a> Spelled<'a> {
    pub fn new(census: &'a BTreeMap<String, Called>) -> Self {
        let mut by: BTreeMap<String, Vec<(&'a String, bool)>> = BTreeMap::new();
        for n in census.keys() {
            for (s, short) in spellings(n) {
                by.entry(s).or_default().push((n, short));
            }
        }
        Spelled(by)
    }

    /// The census methods `name` spells: those of its full type, else the namespace-dropped ones
    /// when they share one type (a property's two accessors).
    pub fn census_of(&self, name: &str) -> Vec<&'a String> {
        let Some(c) = self.0.get(name) else { return Vec::new() };
        let full: Vec<&'a String> = c.iter().filter(|(_, short)| !short).map(|(n, _)| *n).collect();
        if !full.is_empty() {
            return full;
        }
        let ty = |n: &str| n.rsplit_once('.').map(|(t, _)| t.to_owned());
        let types: BTreeSet<_> = c.iter().map(|(n, _)| ty(n)).collect();
        if types.len() == 1 { c.iter().map(|(n, _)| *n).collect() } else { Vec::new() }
    }

    /// `names` (tags, vectors, hits) plus the census methods each spells.
    pub fn canonical(&self, names: BTreeSet<String>) -> BTreeSet<String> {
        let matched: Vec<String> = names.iter().flat_map(|s| self.census_of(s)).cloned().collect();
        names.into_iter().chain(matched).collect()
    }

    /// Census method → the first of `names` spelling it.
    pub fn spelled_by<'n>(&self, names: &'n BTreeSet<String>) -> BTreeMap<&'a String, &'n String> {
        let mut out = BTreeMap::new();
        for s in names {
            for n in self.census_of(s) {
                out.entry(n).or_insert(s);
            }
        }
        out
    }
}

pub fn canonical(names: BTreeSet<String>, census: &BTreeMap<String, Called>) -> BTreeSet<String> {
    Spelled::new(census).canonical(names)
}

pub fn called<'a>(tags: &BTreeSet<String>, census: &'a BTreeMap<String, Called>) -> BTreeSet<&'a String> {
    Spelled::new(census).spelled_by(tags).into_keys().collect()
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
        let hits = called(&new, census).len();
        println!("{:<11}  {:<28} {:>5} {:>7} {:>6}", utc(c.time), b, new.len(), hits, side('+').count());
        n += 1;
        none += usize::from(hits == 0);
        sum += hits;
    }
    println!("{n} merges, {none} tag no called method, {sum} called methods newly tagged");
    Ok(())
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
        let t = line_tags(
            ["    /// port: BaseEntity.HasFlag", "/// port: A.B / C", "// port: X.Y", "/// port: M.Save(SaveInfo) — note"].into_iter(),
        );
        let want = ["A.B", "A.C", "BaseEntity.HasFlag", "M.Save"].map(str::to_owned);
        assert_eq!(t, BTreeSet::from(want));
    }

    #[test]
    fn tags_spell_census_names_loosely() {
        let census: BTreeMap<String, Called> =
            ["UnityEngine.QuaternionEx.LookRotationForcedUp", "DecayEntity.get_BypassInsideDecayMultiplier", "A.B.get_C", "NS.A.B.set_C", "X.Y", "Item.get_amount", "ProtoBuf.Item.get_amount", "P.Q.R", "S.Q.R"]
                .into_iter()
                .map(|n| (n.to_owned(), Called::default()))
                .collect();
        let tags = BTreeSet::from(["QuaternionEx.LookRotationForcedUp", "DecayEntity.BypassInsideDecayMultiplier", "A.B.C", "Y", "Item.amount", "Q.R"].map(str::to_owned));
        let got: Vec<&str> = called(&tags, &census).into_iter().map(String::as_str).collect();
        // `Q.R` is P's or S's: neither counts
        assert_eq!(got, ["A.B.get_C", "DecayEntity.get_BypassInsideDecayMultiplier", "Item.get_amount", "UnityEngine.QuaternionEx.LookRotationForcedUp"]);
        let lone: BTreeMap<String, Called> = ["NS.T.get_P", "NS.T.set_P"].into_iter().map(|n| (n.to_owned(), Called::default())).collect();
        assert_eq!(called(&BTreeSet::from(["T.P".to_owned()]), &lone).len(), 2);
        assert!(canonical(BTreeSet::from(["DecayEntity.BypassInsideDecayMultiplier".to_owned()]), &census).contains("DecayEntity.get_BypassInsideDecayMultiplier"));
    }

    #[test]
    fn nested_types_match_census() {
        let t = line_tags(["/// port: Rust.Ai.Gen2.Critter+State_Deactivate.Enter"].into_iter());
        assert_eq!(t, BTreeSet::from(["Rust.Ai.Gen2.Critter.State_Deactivate.Enter".to_owned()]));
        assert_eq!(census_names(BTreeSet::from(["A+B.C".to_owned()])), BTreeSet::from(["A.B.C".to_owned()]));
    }
}
