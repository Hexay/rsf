use rsf_proto::generated::protobuf::LivestockAcquaintance;
use rsf_server::livestock::familiarity::*;
use rsf_server::livestock::husbandry::thresholds;

fn known(f: &Familiarity) -> Vec<(u64, f32)> {
    f.saved().iter().map(|a| (a.user_id, a.seconds)).collect()
}

fn trust() -> [f32; 4] {
    thresholds(&rsf_ai::livestock::Convars::default())
}

#[test]
fn credits_accumulate_and_forget_after_the_nearby_timeout() {
    let mut cv = rsf_ai::livestock::Convars::default();
    let max = cv.max_trust;
    let mut f = Familiarity::loaded(&[]);
    f.credit(10.0, 7, 1.0, max);
    f.credit(11.0, 7, 0.5, max);
    assert_eq!(known(&f), vec![(7, 1.5)]);
    assert!(!f.tick(12.5, 3.0, &cv), "credited 1.5 s ago: kept");
    assert!(f.tick(14.0, 3.0, &cv));
    assert_eq!(known(&f), vec![(7, 0.5)]);
    cv.familiarity_forget_scale = 0.0;
    assert!(!f.tick(17.0, 3.0, &cv), "0 never forgets");
    cv.familiarity_forget_scale = 3.0;
    f.tick(20.0, 3.0, &cv);
    assert!(known(&f).is_empty(), "forgotten at zero");
}

#[test]
fn a_ninth_player_waits_on_probation_until_it_beats_the_weakest() {
    let max = trust()[3];
    let saved: Vec<_> = (1..=8).map(|u| LivestockAcquaintance { user_id: u, seconds: u as f32 * 10.0 }).collect();
    let mut f = Familiarity::loaded(&saved);
    f.credit(100.0, 99, 6.0, max);
    assert!(!known(&f).iter().any(|a| a.0 == 99));
    f.credit(101.0, 50, 20.0, max);
    assert!(!known(&f).iter().any(|a| a.0 == 50), "probation is held by 99 for 60 s");
    f.credit(102.0, 99, 6.0, max);
    assert_eq!(known(&f)[0], (99, 12.0), "replaces the weakest (10 s)");
}

#[test]
fn credit_clamps_to_max_trust() {
    let t = trust();
    let mut f = Familiarity::loaded(&[]);
    f.credit(0.0, 1, 2000.0, t[3]);
    f.credit(1.0, 1, 5.0, t[3]);
    assert_eq!(known(&f), vec![(1, t[3])]);
    assert!(f.any_at(t[2]));
}
