//! `HealthThresholdToggle`: which armor panels a balloon's health fraction detaches, the most
//! damaged side's first (`DetachedPanelsSync`, the equipment's sync var 0).

use bevy_ecs::prelude::*;

use crate::truth::hab_equipment::Threshold;

/// `sideDamage` and `detachOrder`: server memory only (a loaded armor starts clean).
#[derive(Component, Debug, Clone, Default)]
pub struct Toggle {
    pub side_damage: [f32; 4],
    pub order: Vec<usize>,
    /// `DelayNextUpgradeOnRemoveDuration` (unsaved: 0 once loaded).
    pub delay_on_remove: f32,
}

/// port: HealthThresholdToggle.NoteDamage — `local` = the hit in the balloon's space.
#[crate::probe::hit]
pub fn note_damage(t: &mut Toggle, local: rsf_physics::Vec3, total: f32) {
    if local.length_squared() < 0.01 {
        return;
    }
    let side = if local.x.abs() > local.z.abs() {
        if local.x < 0.0 { 2 } else { 3 }
    } else if local.z >= 0.0 {
        0
    } else {
        1
    };
    t.side_damage[side] += total;
}

/// port: HealthThresholdToggle.NoteHealing
#[crate::probe::hit]
pub fn note_healing(t: &mut Toggle, healed: f32) {
    let k = (1.0 - healed).clamp(0.0, 1.0);
    for d in &mut t.side_damage {
        *d *= k;
    }
}

/// port: HealthThresholdToggle.UpdateDetachedMask
#[crate::probe::hit]
pub fn update_detached_mask(t: &mut Toggle, entries: &[Threshold], mask: i32, fraction: f32) -> i32 {
    rebuild_order(t, entries, mask);
    let n = entries.iter().filter(|e| fraction <= e.disable_at).count();
    t.order.truncate(n);
    while t.order.len() < n {
        let next = pick_next(t, entries);
        t.order.push(next);
    }
    t.order.iter().fold(0, |m, &i| m | 1 << i)
}

/// `RebuildDetachOrder`: a loaded mask, highest threshold first (List.Sort is unstable; the
/// entries' thresholds are distinct).
fn rebuild_order(t: &mut Toggle, entries: &[Threshold], mask: i32) {
    if !t.order.is_empty() || mask == 0 {
        return;
    }
    t.order = (0..entries.len()).filter(|i| mask & 1 << i != 0).collect();
    t.order.sort_by(|&a, &b| entries[b].disable_at.total_cmp(&entries[a].disable_at));
}

fn pick_next(t: &Toggle, entries: &[Threshold]) -> usize {
    let mut best: Option<usize> = None;
    for i in (0..entries.len()).filter(|i| !t.order.contains(i)) {
        if best.is_none_or(|b| better(t, entries, i, b)) {
            best = Some(i);
        }
    }
    // vanilla adds -1 when every entry is taken; `n` never exceeds the entry count
    best.unwrap_or(0)
}

fn better(t: &Toggle, entries: &[Threshold], cand: usize, best: usize) -> bool {
    let (a, b) = (t.side_damage[entries[cand].side], t.side_damage[entries[best].side]);
    if !crate::math::mathf::approximately(a, b) {
        return a > b;
    }
    entries[cand].disable_at > entries[best].disable_at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<Threshold> {
        [(0.9, 2), (0.8, 3), (0.7, 1), (0.6, 0)].map(|(d, s)| Threshold { disable_at: d, side: s }).to_vec()
    }

    #[test]
    fn most_damaged_side_detaches_first() {
        let mut t = Toggle::default();
        note_damage(&mut t, rsf_physics::v3(0.0, 0.0, -2.0), 300.0);
        assert_eq!(update_detached_mask(&mut t, &entries(), 0, 1.0), 0);
        assert_eq!(update_detached_mask(&mut t, &entries(), 0, 0.85), 1 << 2);
        assert_eq!(update_detached_mask(&mut t, &entries(), 1 << 2, 0.75), 1 << 2 | 1);
    }
}
