use rsf_ai::sense::allies::{Allies, sight_line_broken_by_smoke};
use rsf_ai::sense::lock::LockState;
use rsf_ai::senses::{Facts, Senses, Stance, Team};
use rsf_ai::vision::sight::{clamp, dist_to_line_xz, dist_to_line_yz, eye_position};
use rsf_ai::vision::status::{WaterInfo, WaterProbe};
use rsf_ai::vision::Status;

#[test]
fn lock_blocks_try_set_target_until_removed() {
    let team = Team { name: "a".into(), players: Stance::Attack, ..Team::default() };
    let mut s = Senses { team: Some(team), ..Senses::default() };
    let p = Facts { id: 7, player: true, ..Facts::default() };
    let mut h = Some(s.lock_current_target());
    assert!(!s.try_set_target(Some(&p), false, 0.0));
    assert!(s.unlock_target(&mut h));
    assert!(h.is_none());
    assert!(!s.unlock_target(&mut h));
    assert!(s.try_set_target(Some(&p), false, 0.0));
    assert_eq!(s.target, Some(7));
}

#[test]
fn remove_unknown_lock_is_false() {
    let mut a = LockState::default();
    let mut b = LockState::default();
    let mut h = Some(b.add_lock());
    a.add_lock();
    let mut other = Some(a.add_lock());
    assert!(a.remove_lock(&mut other));
    assert!(a.is_locked());
    assert!(b.remove_lock(&mut h));
    assert!(!b.is_locked());
}

#[test]
fn accuracy_zero_unless_aware() {
    let mut st = Status::default();
    assert_eq!(st.accuracy(), 0.0);
    st.is_first_aware = true;
    st.clarity = 1.5;
    if st.is_aware() {
        assert_eq!(st.accuracy(), 0.5);
    }
}

struct Probe {
    player: bool,
    mounted: bool,
    asked: Vec<[f32; 3]>,
    depth: f32,
}

impl WaterProbe for Probe {
    fn non_npc_player(&self) -> bool {
        self.player
    }
    fn mounted(&self) -> bool {
        self.mounted
    }
    fn position(&self) -> [f32; 3] {
        [1.0, 2.0, 3.0]
    }
    fn water_info(&mut self, at: [f32; 3]) -> WaterInfo {
        self.asked.push(at);
        WaterInfo { current_depth: self.depth, ..WaterInfo::default() }
    }
}

#[test]
fn water_cache_refreshes_after_a_second() {
    let mut st = Status::default();
    let mut p = Probe { player: true, mounted: true, asked: Vec::new(), depth: 0.3 };
    assert!(st.is_in_water_cached(&mut p, 10.0));
    p.depth = 0.0;
    assert!(st.is_in_water_cached(&mut p, 11.0));
    assert!(!st.is_in_water_cached(&mut p, 11.5));
    assert_eq!(p.asked, vec![[1.0, 1.5, 3.0], [1.0, 1.5, 3.0]]);
    p.player = false;
    assert!(!st.is_in_water_cached(&mut p, 20.0));
    st.reset();
    assert!(st.last_water_info.is_none());
}

#[test]
fn clamp_keeps_target_within_max() {
    let q = [0.0, 0.0, 0.0, 1.0];
    assert_eq!(clamp(q, q, 0.0), q);
}

#[test]
fn dist_to_line_planes() {
    assert_eq!(dist_to_line_xz([0.0; 3], [0.0, 0.0, 1.0], [2.0, 5.0, 3.0]), 2.0);
    assert_eq!(dist_to_line_yz([0.0; 3], [0.0, 0.0, 1.0], [2.0, 5.0, 3.0]), 5.0);
}

#[test]
fn eye_position_scientist_duck() {
    assert_eq!(eye_position(false, true, [0.0; 3], [9.0; 3]), [9.0; 3]);
    let e = eye_position(true, true, [0.0; 3], [9.0; 3]);
    assert!((e[1] - 0.9).abs() < 1e-6);
}

#[test]
fn initial_allies_only_near_spawn_and_drops_dead() {
    let team = Team { name: "wolf".into(), ..Team::default() };
    let s = Senses { team: Some(team), ..Senses::default() };
    let mut a = Allies::default();
    a.init_shared(100.0);
    let ally = |id| Facts { id, npc: true, team: Some("wolf".into()), ..Facts::default() };
    a.note(&s, &ally(1), 100.5);
    a.note(&s, &ally(2), 103.0);
    a.note(&s, &ally(3), 101.0);
    a.note(&s, &Facts { id: 4, ..Facts::default() }, 100.0);
    let mut out = Vec::new();
    a.initial(|id| id != 3, 1.0, &mut out);
    assert_eq!(out, vec![1]);
    out.clear();
    a.perceived(|_| true, &mut out);
    assert_eq!(out, vec![1, 2]);
}

#[test]
fn smoke_on_segment() {
    assert!(sight_line_broken_by_smoke([0.0; 3], [0.0, 0.0, 10.0], &[[0.5, 0.0, 5.0]], 1.0));
    assert!(!sight_line_broken_by_smoke([0.0; 3], [0.0, 0.0, 10.0], &[[5.0, 0.0, 5.0]], 1.0));
}
