//! The fill check's tsv and its `.groups.tsv` (docs/net/replay/FILLCHECK.md).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

/// A cast row's detail past this is per entity, not part of its cause.
pub const CAUSE_END: &str = "; ids ";

pub struct Report {
    rows: Vec<String>,
    groups: BTreeMap<String, (u32, String)>,
    pub out: PathBuf,
}

impl Report {
    pub fn new(out: PathBuf) -> Self {
        Self { rows: Vec::new(), groups: BTreeMap::new(), out }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn row(&mut self, nsub: usize, f: u64, pop: &str, at: Option<(usize, Option<usize>)>, kind: &str, v: &str, o: &str, detail: String) {
        let (k, t) = at.map_or(("-".into(), "-".into()), |(k, t)| (k.to_string(), t.map_or("-".into(), |t| t.to_string())));
        let row = format!("{f}\t{nsub}\t{pop}\t{k}\t{t}\t{kind}\t{v}\t{o}\t{detail}");
        let cause = match kind.trim_start_matches('~') {
            "cast" => format!("{kind}\t{}", detail.split(CAUSE_END).next().unwrap_or("")),
            "height" | "factor" | "count" => kind.to_string(),
            _ => format!("{kind}\t{v} -> {o}"),
        };
        let g = self.groups.entry(cause).or_insert((0, row.clone()));
        g.0 += 1;
        self.rows.push(row);
    }

    /// Appends the new rows; rewrites the groups (outcome-changing causes first).
    pub fn flush(&mut self) -> std::io::Result<()> {
        if let Some(d) = self.out.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.out)?;
        for r in self.rows.drain(..) {
            writeln!(f, "{r}")?;
        }
        let mut g = std::fs::File::create(self.out.with_extension("groups.tsv"))?;
        writeln!(g, "count\tcause\tfirst (f sub pop sample try kind vanilla ours detail)")?;
        let mut groups: Vec<_> = self.groups.iter().collect();
        groups.sort_by_key(|(cause, (n, _))| (cause.starts_with('~'), std::cmp::Reverse(*n)));
        for (cause, (n, first)) in groups {
            writeln!(g, "{n}\t{cause}\t{first}")?;
        }
        Ok(())
    }
}
