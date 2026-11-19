//! One entity field's or one static's value per paired frame: `--around N` (±N paired frames of
//! its first difference) or `--series all|diff` (every paired frame, or only differing ones, at
//! most `--max` lines).

use std::fmt::Write as _;

use super::super::ids::IdMap;
use super::super::tree::{IdKind, Val};
use super::load::{FIELD, Frame};
use super::report::Report;
use super::Flags;
use crate::regress::flag;

pub const MAX: usize = 200;

pub enum Target {
    Ent { vid: u64, oid: u64, path: String },
    Static(String),
}

impl Target {
    fn label(&self) -> String {
        match self {
            Self::Ent { vid, path, .. } => format!("{vid} {path}"),
            Self::Static(p) => format!("static {p}"),
        }
    }

    /// Vanilla's value (ids in ours' space) and ours', in one pair; `None` when vanilla has none.
    fn get(&self, ids: &IdMap, v: &Frame, o: &Frame) -> Option<(Option<Val>, Option<Val>)> {
        let (vl, ol) = match self {
            Self::Ent { vid, oid, path } => (v.ents.get(vid)?.leaves.get(path), o.ents.get(oid).and_then(|e| e.leaves.get(path))),
            Self::Static(p) => (Some(v.statics.get(p)?), o.statics.get(p)),
        };
        let vl = vl.map(|x| match x {
            Val::Id(k, id) => Val::Id(*k, ids.get(*k, *id).unwrap_or(*id)),
            x => x.clone(),
        });
        Some((vl, ol.cloned()))
    }
}

/// `--static P`, else `--ent` (default: the first differing entity) with `--field` (default: its
/// first differing path). `Err` = a note why there is nothing to show.
pub fn target(r: &Report, ids: &IdMap, flags: &Flags) -> Result<Result<Target, String>, String> {
    if let Some(p) = flag(flags, "static") {
        let p = if p.starts_with(FIELD) { p.to_owned() } else { format!("{FIELD}{p}") };
        return Ok(Ok(Target::Static(p)));
    }
    let vid = match flag(flags, "ent") {
        Some(e) => e.parse().map_err(|e| format!("--ent: {e}"))?,
        None => r.first.as_ref().map_or(0, |h| h.vanilla_id),
    };
    let first = r.entities.iter().find(|e| e.first.vanilla_id == vid).map(|e| e.first.path.clone());
    let Some(path) = flag(flags, "field").map(str::to_owned).or(first) else {
        return Ok(Err(format!("entity {vid} never differs; pass --field (or --static)")));
    };
    Ok(Ok(Target::Ent { vid, oid: ids.get(IdKind::Net, vid).unwrap_or(vid), path }))
}

fn row(s: &mut String, v: &Frame, o: &Frame, vl: &Option<Val>, ol: &Option<Val>) {
    let show = |l: &Option<Val>| l.as_ref().map_or("-".to_owned(), Val::show);
    let mark = if vl == ol { ' ' } else { '!' };
    _ = writeln!(s, "{mark} f{}/{} tt {:.4}  vanilla {}  ours {}", v.f, o.f, v.tt, show(vl), show(ol));
}

pub enum Mode {
    /// ±N paired frames of the first difference.
    Around(usize),
    All,
    Diff,
}

pub fn mode(flags: &Flags) -> Result<Option<Mode>, String> {
    match (flag(flags, "series"), flag(flags, "around")) {
        (Some("all"), _) => Ok(Some(Mode::All)),
        (Some("diff"), _) => Ok(Some(Mode::Diff)),
        (Some(o), _) => Err(format!("--series {o}: want all or diff")),
        (None, Some(n)) => n.parse().map(|n| Some(Mode::Around(n))).map_err(|e| format!("--around: {e}")),
        (None, None) => Ok(None),
    }
}

/// The series text for `t` over `pairs`.
pub fn render(t: &Target, mode: &Mode, max: usize, ids: &IdMap, van: &[Frame], ours: &[Frame], pairs: &[(usize, usize)]) -> String {
    let rows: Vec<(usize, usize, Option<Val>, Option<Val>)> =
        pairs.iter().filter_map(|&(i, j)| t.get(ids, &van[i], &ours[j]).map(|(a, b)| (i, j, a, b))).collect();
    let differ: Vec<usize> = (0..rows.len()).filter(|&k| rows[k].2 != rows[k].3).collect();
    let mut s = String::new();
    let at = |k: usize| van[rows[k].0].f;
    let span = match (differ.first(), differ.last()) {
        (Some(&a), Some(&b)) => format!(", first f{} last f{}", at(a), at(b)),
        _ => String::new(),
    };
    _ = writeln!(s, "-- {}: {} of {} paired frames differ{span}", t.label(), differ.len(), rows.len());
    let shown: Vec<usize> = match *mode {
        Mode::Around(n) => {
            let c = differ.first().copied().unwrap_or(0);
            (c.saturating_sub(n)..(c + n + 1).min(rows.len())).collect()
        }
        Mode::All => (0..rows.len()).collect(),
        Mode::Diff => differ,
    };
    for &k in shown.iter().take(max) {
        let (i, j, a, b) = &rows[k];
        row(&mut s, &van[*i], &ours[*j], a, b);
    }
    if shown.len() > max {
        _ = writeln!(s, "  … {} more (--max)", shown.len() - max);
    }
    s
}
