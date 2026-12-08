//! `SurveyCharge.Explode`'s deposit half: the resurvey cooldown and which entries throw ore.

use super::deposit::{Deposit, ITEM};

/// `Time.realtimeSinceStartup - lastSurveyTime < 10f`: the cell was surveyed too recently.
pub const RESURVEY_SECONDS: f32 = 10.0;

/// port: SurveyCharge.Explode (the deposit gate) — false while the cell's last survey is under
/// 10 s old; else stamps `lastSurveyTime`.
pub fn take_survey(d: &mut Deposit, now: f32) -> bool {
    if now - d.last_survey_time < RESURVEY_SECONDS {
        return false;
    }
    d.last_survey_time = now;
    true
}

/// port: SurveyCharge.Explode (the drop loop) — per solid ITEM entry with ≥ 1000 left, in order,
/// its item and `Clamp(CeilToInt(2.5 / workNeeded * 10), 0, 5)` one-item drops. Any entry (even
/// with 0 drops) means a crater. Gotcha: the oil crater is unreachable (`isLiquid` is tested
/// inside `!isLiquid`), so it is always `craterPrefab`.
pub fn drops(d: &Deposit) -> Vec<(i32, i32)> {
    d.entries
        .iter()
        .filter(|e| e.spawn_type == ITEM && !e.liquid && e.amount >= 1000)
        .map(|e| (e.itemid, rsf_unity::mathf::ceil_to_int(2.5 / e.work_needed * 10.0).clamp(0, 5)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_gates() {
        let mut d = Deposit::default();
        d.add(Some(1), 50_000, 0.4, false);
        d.add(Some(2), 50_000, 4.0, false);
        d.add(Some(3), 7_000, 40.0, false);
        d.add(Some(4), 999, 0.4, false);
        d.add(Some(5), 9_000, 9.0, true);
        assert_eq!(drops(&d), vec![(1, 5), (2, 5), (3, 1)]);
        assert!(take_survey(&mut d, 3.0));
        assert!(!take_survey(&mut d, 12.9));
        assert!(take_survey(&mut d, 13.0));
    }
}
