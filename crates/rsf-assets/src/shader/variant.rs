//! Which compiled variant the client runs for a material: the enabled keywords (material's valid
//! keywords plus the global keywords the renderer sets) restricted to the keywords the stage
//! was compiled with (`m_SerializedKeywordStateMask`, indices into the shader's keyword names),
//! then an exact keyword-set match. Without one, Unity takes the closest variant: most matching
//! keywords, then fewest extra ones, then the first listed. A keyword every variant of the stage
//! carries (Rust/Standard's `_PARTICLELAYER_ON`) is always on and never counts as extra.

use super::program::{Stage, SubProgram, pass_value, sub_programs};
use crate::object::Value;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    pub index: usize,
    pub program: SubProgram,
    pub exact: bool,
    /// Wanted keywords the chosen variant lacks, and keywords it has that were not wanted.
    pub missing: Vec<String>,
    pub extra: Vec<String>,
    /// The enabled keywords this stage distinguishes.
    pub wanted: Vec<String>,
}

/// Keyword names this stage's variants are keyed on.
pub fn stage_keywords(full: &Value<'_>, sub: usize, pass: usize, stage: Stage) -> BTreeSet<String> {
    let names = full
        .path("m_ParsedForm.m_KeywordNames")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let mask: Vec<i64> = pass_value(full, sub, pass)
        .and_then(|p| p.get(stage.field()))
        .and_then(|p| p.get("m_SerializedKeywordStateMask"))
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_i64)
        .collect();
    let from_mask: BTreeSet<String> = mask
        .iter()
        .filter_map(|&i| names.get(i as usize).and_then(Value::as_str))
        .map(str::to_string)
        .collect();
    // Every keyword the variants carry is distinguished whatever the mask says.
    let used = sub_programs(full, sub, pass, stage)
        .into_iter()
        .flat_map(|s| s.keywords)
        .collect::<BTreeSet<_>>();
    from_mask.union(&used).cloned().collect()
}

/// Picks the variant for `enabled` keywords among a stage's `programs`.
pub fn select(
    programs: &[SubProgram],
    stage_kw: &BTreeSet<String>,
    enabled: &[&str],
) -> Option<Selection> {
    let wanted: BTreeSet<&str> = enabled
        .iter()
        .copied()
        .filter(|k| stage_kw.contains(*k))
        .collect();
    let score = |p: &SubProgram| {
        let have: BTreeSet<&str> = p.keywords.iter().map(String::as_str).collect();
        let hits = have.intersection(&wanted).count();
        let extra = have.difference(&wanted).count();
        (hits, usize::MAX - extra)
    };
    let (index, program) = programs
        .iter()
        .enumerate()
        .rev()
        .max_by_key(|(_, p)| score(p))?;
    let have: BTreeSet<&str> = program.keywords.iter().map(String::as_str).collect();
    // Keywords every variant carries were compiled always-on: not a mismatch.
    let universal: BTreeSet<&str> = programs
        .iter()
        .map(|p| {
            p.keywords
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
        })
        .reduce(|a, b| a.intersection(&b).copied().collect())
        .unwrap_or_default();
    let missing: Vec<String> = wanted.difference(&have).map(|s| s.to_string()).collect();
    let extra: Vec<String> = have
        .difference(&wanted)
        .filter(|k| !universal.contains(*k))
        .map(|s| s.to_string())
        .collect();
    Some(Selection {
        index,
        program: program.clone(),
        exact: missing.is_empty() && extra.is_empty(),
        missing,
        extra,
        wanted: wanted.iter().map(|s| s.to_string()).collect(),
    })
}

/// [`select`] over the stage's variants of `full`.
pub fn select_in(
    full: &Value<'_>,
    sub: usize,
    pass: usize,
    stage: Stage,
    enabled: &[&str],
) -> Option<Selection> {
    let programs = sub_programs(full, sub, pass, stage);
    select(&programs, &stage_keywords(full, sub, pass, stage), enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(blob: usize, kw: &[&str]) -> SubProgram {
        SubProgram {
            blob,
            params_blob: None,
            gpu_program_type: 19,
            requirements: 0,
            keywords: kw.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn kw(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn exact_match_wins_and_unknown_keywords_are_ignored() -> Result<(), &'static str> {
        let progs = [sp(0, &[]), sp(1, &["A"]), sp(2, &["A", "B"])];
        let s = select(&progs, &kw(&["A", "B"]), &["A", "ZZZ"]).ok_or("none")?;
        assert_eq!((s.program.blob, s.exact), (1, true));
        let s = select(&progs, &kw(&["A", "B"]), &[]).ok_or("none")?;
        assert_eq!((s.program.blob, s.exact), (0, true));
        Ok(())
    }

    #[test]
    fn keywords_in_every_variant_are_always_on() -> Result<(), &'static str> {
        let progs = [sp(0, &["P"]), sp(1, &["A", "P"])];
        let s = select(&progs, &kw(&["A", "P"]), &["A"]).ok_or("none")?;
        assert_eq!((s.program.blob, s.exact), (1, true));
        Ok(())
    }

    #[test]
    fn closest_prefers_hits_then_fewer_extras_then_first() -> Result<(), &'static str> {
        let progs = [
            sp(0, &["A", "C"]),
            sp(1, &["A", "B", "C"]),
            sp(2, &["A", "D"]),
        ];
        let all = kw(&["A", "B", "C", "D"]);
        let s = select(&progs, &all, &["A", "B"]).ok_or("none")?;
        assert_eq!((s.program.blob, s.exact), (1, false));
        assert_eq!(s.extra, vec!["C".to_string()]);
        let s = select(&progs, &all, &["A"]).ok_or("none")?;
        assert_eq!(s.program.blob, 0);
        Ok(())
    }
}
