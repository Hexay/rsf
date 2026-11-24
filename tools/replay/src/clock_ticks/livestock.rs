use std::collections::BTreeMap;

use super::Rec;

pub const KIND: &str = "livestock_cond";

/// The `livestock_cond` lines written at mark `from` (tools/tap LivestockTap): per net id,
/// (`conditionUnsentHealth` bits, `DecayStarted`). Pins `clock_ticks.livestock_cond`
/// (rsf_server::livestock::condition). A window without a start mark gets none.
pub fn at_mark(recs: &[Rec], from: Option<&str>) -> BTreeMap<u64, (u32, bool)> {
    let Some(from) = from else { return BTreeMap::new() };
    recs.iter()
        .filter(|r| r.clock == KIND && r.label.as_deref() == Some(from))
        .filter_map(|r| Some((r.ent?, (r.unsent?, r.decay?))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(label: &str, ent: u64, unsent: u32) -> Rec {
        Rec { clock: KIND.into(), tt: Some(1), label: Some(label.into()), ent: Some(ent), unsent: Some(unsent), decay: Some(ent == 2), ..Default::default() }
    }

    #[test]
    fn only_the_start_marks_lines() {
        let recs = [line("a", 1, 10), line("b", 1, 11), line("b", 2, 12)];
        assert_eq!(at_mark(&recs, Some("b")), BTreeMap::from([(1, (11, false)), (2, (12, true))]));
        assert!(at_mark(&recs, None).is_empty());
    }
}
