use rsf_server::vehicle::balloon_equip::panels::*;
use rsf_server::truth::hab_equipment::Threshold;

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
