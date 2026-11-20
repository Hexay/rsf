use rsf_server::determinism::start::*;
use crate::entity::invoke_handler::reschedule;

/// Dues from vanilla det run out/det/l3's det-invokes.txt (sentry 1361).
#[test]
fn start_due_and_reschedule_match_vanilla() {
    let site = "NPCAutoTurret/AutoTurret.ServerDo//assets/content/props/sentry_scientists/sentry.bandit.static.prefab@3e93cb60,40a1b421,c354e8ba";
    let (due, next) = (f32::from_bits(0x3c5b_bfc6), f32::from_bits(0x3b01_5f00));
    assert_eq!(phase(site) * 0.03, due);
    // frame 1 (t = 1/32): rescheduled, plus the jitter vanilla drew, is its next listed due
    let mut g = crate::rand::UnityRandom::init_state(1);
    (0..6).for_each(|_| _ = g.next_u32());
    let jitter = g.range(-0.05, 0.05);
    assert_eq!(reschedule(1.0 / 32.0, due, 0.03) + jitter, next);
}
