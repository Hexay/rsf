//! What the decompiled code says about a recorded path: whether a fn can read it, and the enum it holds.
//! Both tables come from tools/vector-reads.py.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

fn lines(t: &'static str) -> impl Iterator<Item = &'static str> {
    t.lines().filter(|l| !l.starts_with('#'))
}

/// fn → the folded member names it or a callee loads (`*`: any); the row `*` names every member the table knows.
static READS: LazyLock<HashMap<&str, HashSet<&str>>> = LazyLock::new(|| {
    lines(include_str!("../../../data/vectors/reads.tsv")).filter_map(|l| l.split_once('\t')).map(|(f, r)| (f, r.split(',').collect())).collect()
});

/// What an enum path can hold.
pub enum Kind {
    /// A `[Flags]` enum's defined bits.
    Flags(u64),
    Values(Vec<i64>),
}

static KINDS: LazyLock<HashMap<&str, Kind>> = LazyLock::new(|| {
    let row = |l: &'static str| {
        let mut c = l.rsplitn(3, '\t');
        let (of, kind, path) = (c.next()?, c.next()?, c.next()?);
        let values = || of.split(',').filter_map(|x| x.parse().ok()).collect();
        Some((path, if kind == "flags" { Kind::Flags(of.parse().ok()?) } else { Kind::Values(values()) }))
    };
    lines(include_str!("../../../data/vectors/enum-paths.tsv")).filter_map(row).collect()
});

/// `owner` = a node's type or `arg:<fn>`.
pub fn kind(owner: &str, path: &str) -> Option<&'static Kind> {
    KINDS.get(format!("{owner}\t{path}").as_str())
}

/// As tools/vector-reads.py `fold`: `<X>k__BackingField`, `_x`, `m_x` and `X` are one member.
fn fold(seg: &str) -> String {
    let s = seg.split('@').next().unwrap_or(seg);
    let s = s.strip_prefix('<').and_then(|s| s.strip_suffix(">k__BackingField")).unwrap_or(s);
    s.strip_prefix("m_").or_else(|| s.strip_prefix('_')).unwrap_or(s).to_lowercase()
}

/// Whether `f` or a callee may load `path`: by its last segment the code names at all (`items.Count` → `items`).
/// Anything unknown counts as read.
pub fn can(f: &str, path: &str) -> bool {
    let Some(row) = READS.get(f.replace('+', ".").as_str()).filter(|r| !r.contains("*")) else { return true };
    let named = path.rsplit('.').map(fold).find(|s| READS["*"].contains(s.as_str()));
    named.is_none_or(|s| row.contains(s.as_str()))
}

/// Whether [`can`] knows what `f` reads.
pub fn known(f: &str) -> bool {
    READS.get(f.replace('+', ".").as_str()).is_some_and(|r| !r.contains("*"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_getter_reads_its_own_field_only() {
        assert!(can("BaseEntity.IsOnFire", "flags") && can("BaseEntity.IsOnFire", "parent._flags"));
        assert!(!can("BaseEntity.IsOnFire", "lifestate"));
        assert!(can("No.Such", "lifestate") && !known("No.Such"), "unknown counts as read");
        assert!(matches!(kind("ANDSwitch", "flags"), Some(Kind::Flags(_))));
    }
}
