//! `frames_pre` (SaveClockTap.PreRoll): the runs a start mark re-wrote, back to the oldest live
//! animal's last entry, put before the slice's own frames so a restore walks recorded frames.

use super::{Kinds, Rec};

/// The pre-roll's runs before the slice's first `frames` record (by frame number), oldest first,
/// each with how many of its frames precede that one (a run reaching it is cut there; its `tt`
/// stays its first frame's).
pub(super) fn selected<'a>(recs: &[&'a Rec]) -> Vec<(&'a Rec, usize)> {
    let first = recs.iter().find(|r| r.clock == "frames").and_then(|r| r.f).unwrap_or(i64::MAX);
    let mut pre: Vec<&Rec> = recs.iter().copied().filter(|r| r.clock == "frames_pre" && r.f.is_some_and(|f| f < first) && r.tt.is_some()).collect();
    pre.sort_by_key(|r| r.f);
    pre.dedup_by_key(|r| r.f);
    pre.into_iter().map(|r| (r, usize::try_from(first - r.f.unwrap_or_default()).unwrap_or(usize::MAX).min(r.dts.len()))).collect()
}

/// [`selected`] as (`frame_runs` entries from index 0, dts).
pub(super) fn runs(recs: &[&Rec]) -> (Vec<[u32; 2]>, Vec<u32>) {
    let (mut runs, mut dts) = (Vec::new(), Vec::new());
    for (r, n) in selected(recs) {
        runs.push([u32::try_from(dts.len()).unwrap_or(u32::MAX), r.tt.unwrap_or_default()]);
        dts.extend(&r.dts[..n]);
    }
    (runs, dts)
}

/// How many frames [`runs`] puts before the slice's (every index into `frames` moves by it).
pub(super) fn len(recs: &[Rec]) -> u32 {
    let recs: Vec<&Rec> = recs.iter().filter(|r| r.clock == "frames" || r.clock == "frames_pre").collect();
    u32::try_from(runs(&recs).1.len()).unwrap_or(u32::MAX)
}

/// `save_rt`'s frame indices moved past `n` prepended frames.
pub(super) fn shift_save_rt(out: &mut Kinds, n: u32) {
    for t in out.get_mut("save_rt").into_iter().flat_map(|m| m.values_mut()).flatten() {
        t.fi = t.fi.map(|i| i + n);
    }
}
