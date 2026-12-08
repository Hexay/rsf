use rsf_ai::fsm::default_state_name;
use rsf_ai::fsm::trans::trans_name;
use rsf_ai::scientist::shooting::{Ammo, Weapon, get_entity_point_to_shoot_at, should_reload};
use rsf_ai::sense::growl::{Growl, GrowlTarget, is_in_target_view_cone};
use rsf_ai::sense::zone::{NpcZone, ZoneComponent, get_for_point};

fn rifle(contents: i32) -> Weapon {
    Weapon { ammo: Ammo::Projectile { contents, built_in_size: 30 }, effective_range: 50.0, repeat_delay: 0.1 }
}

#[test]
fn reload_thresholds() {
    assert!(!should_reload(None, 0.5));
    assert!(should_reload(Some(&rifle(15)), 0.5));
    assert!(!should_reload(Some(&rifle(16)), 0.5));
    assert!(!should_reload(Some(&rifle(1)), 0.0));
    assert!(should_reload(Some(&rifle(0)), 0.0));
    let other = Weapon { ammo: Ammo::Other, ..rifle(0) };
    assert!(should_reload(Some(&other), 0.5));
    assert_eq!(get_entity_point_to_shoot_at([0.3, 0.9, 0.3], [1.0, 2.0, 3.0]), [1.0, 2.9, 3.0]);
}

#[test]
fn view_cone() {
    assert!(!is_in_target_view_cone([0.0; 3], None, 60.0));
    let facing_us = Some(([0.0, 0.0, 10.0], [0.0, 0.0, -1.0]));
    assert!(is_in_target_view_cone([0.0; 3], facing_us, 60.0));
    let away = Some(([0.0, 0.0, 10.0], [0.0, 0.0, 1.0]));
    assert!(!is_in_target_view_cone([0.0; 3], away, 60.0));
}

fn tgt(dist: f32) -> GrowlTarget {
    GrowlTarget { id: 9, player: true, position: [0.0, 0.0, dist], time_not_watched: Some(1.0), in_view_cone: false }
}

#[test]
fn growl_three_times_then_stops() {
    let mut g = Growl::default();
    let (rpcs, grew) = g.tick(Some(&tgt(40.0)), [0.0; 3], 0.0, 0.0, |_| true);
    assert_eq!(rpcs, vec![(9, true)]);
    assert!(grew);
    assert!(!g.tick(Some(&tgt(25.0)), [0.0; 3], 2.0, 2.0, |_| true).1);
    assert!(g.tick(Some(&tgt(25.0)), [0.0; 3], 5.0, 5.0, |_| true).1);
    assert!(!g.tick(Some(&tgt(25.0)), [0.0; 3], 10.0, 10.0, |_| true).1);
    assert!(g.tick(Some(&tgt(15.0)), [0.0; 3], 11.0, 11.0, |_| true).1);
    assert!(!g.tick(Some(&tgt(1.0)), [0.0; 3], 20.0, 20.0, |_| true).1);
    assert_eq!(g.destroy_shared(|_| true), vec![(9, false)]);
}

#[test]
fn zones() {
    let z = |x: f32| NpcZone { position: [x, 0.0, 0.0], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3], bounds_center: [0.0; 3], bounds_size: [10.0, 3.5, 10.0] };
    let zs = vec![z(0.0), z(100.0)];
    assert_eq!(get_for_point(&zs, [101.0, 0.0, 0.0], false), Some(1));
    assert_eq!(get_for_point(&zs, [40.0, 0.0, 0.0], false), None);
    assert_eq!(get_for_point(&zs, [60.0, 0.0, 0.0], true), Some(1));
    let mut c = ZoneComponent::default();
    assert!(c.is_point_inside_zone(&zs, [500.0, 0.0, 0.0]));
    c.init_shared(&zs, [1.0, 0.0, 1.0]);
    assert!(!c.is_point_inside_zone(&zs, [500.0, 0.0, 0.0]));
    assert!(c.is_in_same_zone(&zs, None, [2.0, 0.0, 2.0]));
    assert!(!c.is_in_same_zone(&zs, Some(Some(1)), [2.0, 0.0, 2.0]));
    c.abandon_zone();
    assert!(c.is_point_inside_zone(&zs, [500.0, 0.0, 0.0]));
}

#[test]
fn hurt_stagger_and_side() {
    use rsf_ai::fsm::states::anim::PlayAnimation;
    use rsf_ai::fsm::states::react::{Hit, Hurt};
    let mut h = Hurt::new(PlayAnimation::default());
    h.strong_hit_l = Some("L".into());
    h.strong_hit_r = Some("R".into());
    let hit = Hit { attack_normal: [1.0, 0.0, 0.0], damage_total: 20.0, has_heat: false, initiator: None };
    assert!(h.should_stagger(60.0, 100.0, &hit));
    assert!(!h.should_stagger(80.0, 100.0, &hit));
    assert!(!h.should_stagger(40.0, 100.0, &hit));
    assert_eq!(h.pick_strong_hit(&hit, [1.0, 0.0, 0.0]).as_deref(), Some("L"));
    assert_eq!(h.pick_strong_hit(&hit, [-1.0, 0.0, 0.0]).as_deref(), Some("R"));
}

#[test]
fn names() {
    assert_eq!(default_state_name("State_MoveToTarget"), "MoveToTarget");
    assert_eq!(trans_name(true, "Trans_HasTarget"), "!HasTarget");
}
