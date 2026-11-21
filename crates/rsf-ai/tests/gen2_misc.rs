//! SimpleShark steering/brain, LivestockCensus, LivestockCorpse and BaseNPC2, cases from the decompile.

use rsf_ai::animal::base_npc2::{self, MountSlot, Npc2Env};
use rsf_ai::animal::shark::{CastHit, SharkConvars, SharkEnv, SharkState, SimpleShark};
use rsf_ai::livestock::Livestock;
use rsf_ai::livestock::census::{Census, DeathCause, DeathHit, cause_of};
use rsf_ai::livestock::corpse::{DeadAnimal, LivestockCorpse};
use rsf_ai::livestock::produce::Fleece;
use rsf_ai::livestock::shear::{ItemAmount, ShearParams};
use rsf_ai::livestock::sync::SyncQueue;
use rsf_ai::math::V3;

#[derive(Default)]
struct Sea {
    t: f32,
    pos: V3,
    rot: [f32; 4],
    cv: SharkConvars,
    eyes: Option<V3>,
    flags: Vec<(u32, bool)>,
    near_players: bool,
}

impl SharkEnv for Sea {
    fn convars(&self) -> SharkConvars {
        self.cv
    }
    fn is_server(&self) -> bool {
        true
    }
    fn realtime(&self) -> f32 {
        self.t
    }
    fn delta_time(&self) -> f32 {
        0.1
    }
    fn position(&mut self) -> V3 {
        self.pos
    }
    fn set_position(&mut self, p: V3) {
        self.pos = p;
    }
    fn rotation(&mut self) -> [f32; 4] {
        self.rot
    }
    fn set_rotation(&mut self, q: [f32; 4]) {
        self.rot = q;
    }
    fn water_and_terrain_surface(&mut self, _p: V3) -> (f32, f32) {
        (0.0, -20.0)
    }
    fn water_surface(&mut self, _p: V3) -> f32 {
        0.0
    }
    fn sphere_cast(&mut self, _o: V3, _r: f32, _d: V3, _m: f32, _mask: i32) -> Option<CastHit> {
        None
    }
    fn point_on_circle(&self, c: V3, r: f32, deg: f32) -> V3 {
        let a = f64::from(deg).to_radians();
        [c[0] + r * a.cos() as f32, c[1], c[2] + r * a.sin() as f32]
    }
    fn draw_range(&mut self, _s: &'static str, _min: f32, _max: f32) -> f32 {
        0.0
    }
    fn has_close_connections(&mut self, _p: V3, _r: f32) -> bool {
        self.near_players
    }
    fn players_in_sphere_fast(&mut self, _p: V3, _r: f32) -> Vec<(u64, bool)> {
        vec![(5, true), (6, false)]
    }
    fn valid_target(&mut self, _p: u64) -> bool {
        true
    }
    fn player_eyes(&mut self, _p: u64) -> Option<V3> {
        self.eyes
    }
    fn player_center_point(&mut self, _p: u64) -> V3 {
        [0.0; 3]
    }
    fn bite(&mut self, _p: u64, _a: f32) {}
    fn blood_cloud(&mut self, _p: V3) {}
    fn health_fraction(&mut self) -> f32 {
        1.0
    }
    fn restore_health(&mut self) {}
    fn is_invoking_kill(&mut self) -> bool {
        false
    }
    fn invoke_kill(&mut self, _d: f32) {}
    fn invoke_sleep_checks(&mut self) {}
    fn set_flag_networked(&mut self, f: u32, v: bool) {
        self.flags.push((f, v));
    }
}

#[test]
fn shark_water_clamp_band() {
    let mut e = Sea::default();
    let s = SimpleShark::default();
    assert_eq!(s.water_clamp(&mut e, [0.0, 5.0, 0.0])[1], -1.0, "minSurfaceDist below the surface");
    assert_eq!(s.water_clamp(&mut e, [0.0, -30.0, 0.0])[1], -18.0, "minFloorDist above the bed");
    e.cv.force_surface_amount = 0.5;
    assert_eq!(s.water_clamp(&mut e, [0.0, -10.0, 0.0])[1], 0.5);
}

#[test]
fn shark_init_patrols_and_targets() {
    let mut e = Sea { pos: [0.0, -5.0, 0.0], rot: [0.0, 0.0, 0.0, 1.0], ..Default::default() };
    let mut s = SimpleShark { min_speed: 2.0, max_speed: 6.0, ..Default::default() };
    s.server_init(&mut e);
    assert_eq!(s.patrol_path.len(), 32);
    // ring at 2r, pulled in by r towards the centre: 20 m out at 11.25° steps
    let p = s.patrol_path[31];
    assert!((p[0] - 20.0).abs() < 1e-3 && p[2].abs() < 1e-3, "{p:?}");
    assert_eq!(e.pos, s.patrol_path[0]);
    s.think(&mut e, 0.1);
    assert_eq!(s.current_state, Some(SharkState::Idle));
    assert_eq!(e.flags.last(), Some(&(0x8, false)));
    e.near_players = true;
    e.eyes = Some([1.0, -1.0, 0.0]);
    e.t = 1.0;
    s.think(&mut e, 0.1);
    assert_eq!(s.target, Some(6), "the first non-client valid player");
    s.think(&mut e, 0.1);
    assert_eq!(s.current_state, Some(SharkState::Attack));
    assert!(s.is_startled(&e), "attack state startles while it can attack");
}

#[test]
fn census_causes_and_areas() {
    assert_eq!(cause_of(None), DeathCause::OldAge);
    let starve = DeathHit { hunger: Some(true), ..Default::default() };
    assert_eq!(cause_of(Some(&starve)), DeathCause::Neglect);
    let shot = DeathHit { hunger: Some(true), has_initiator: true, has_initiator_player: true };
    assert_eq!(cause_of(Some(&shot)), DeathCause::Killed);
    assert_eq!(cause_of(Some(&DeathHit { hunger: None, has_initiator: true, ..Default::default() })), DeathCause::Other);
    let mut c = Census::default();
    c.areas.push(rsf_ai::livestock::census::AreaTally { centre: [0.0; 3], radius: 10.0, ..Default::default() });
    c.record_death(Some(&starve), [3.0, 0.0, 4.0]);
    c.record_death(None, [30.0, 0.0, 0.0]);
    assert_eq!(c.deaths, [1, 1, 0, 0]);
    assert_eq!(c.areas[0].deaths, [0, 1, 0, 0]);
}

#[derive(Default)]
struct Q(Vec<u8>);

impl SyncQueue for Q {
    fn queue_sync_var(&mut self, id: u8) {
        self.0.push(id);
    }
}

#[test]
fn corpse_copies_the_sheep() {
    let cv = rsf_ai::livestock::Convars { genes_enabled: false, ..Default::default() };
    let a = Livestock { genes: 3, is_male: true, animal_name: Some("Dolly".into()), ..Default::default() };
    let f = Fleece { shorn_quadrants: 0b1000 };
    let p = ShearParams { shear_items: vec![Some(ItemAmount { item: Some(77), amount: 8.0 }), None], ..Default::default() };
    let mut c = LivestockCorpse::default();
    let mut q = Q::default();
    let mut d = Vec::new();
    c.server_init_corpse(&mut q, &cv, Some(DeadAnimal { animal: &a, sheep: Some((&f, &p)) }), Some(&mut d));
    assert_eq!(q.0, [0, 1, 2, 3]);
    assert_eq!((c.genes, c.is_male, c.shorn_fleece), (3, true, 8));
    assert_eq!(d, [ItemAmount { item: Some(77), amount: 6.0 }], "8 - QuarterSplit(8, 1)");
}

#[derive(Default)]
struct Npc {
    flags: Vec<(u32, bool)>,
    brains: i32,
    reclaim: Option<(u64, i32)>,
    released: Vec<u64>,
    paused: bool,
}

impl Npc2Env for Npc {
    fn is_server(&self) -> bool {
        true
    }
    fn set_flag_networked(&mut self, f: u32, v: bool) {
        self.flags.push((f, v));
    }
    fn has_mountable(&mut self, _h: u64) -> bool {
        true
    }
    fn release_anchor(&mut self, h: u64) {
        self.released.push(h);
    }
    fn reclaim_parent_anchor(&mut self) -> Option<(u64, i32)> {
        self.reclaim
    }
    fn pause_mount_agent(&mut self) {
        self.paused = true;
    }
    fn resume_mounted_state(&mut self) {}
    fn npc_health_multiplier(&self) -> f32 {
        0.001
    }
    fn add_brain(&mut self) {
        self.brains += 1;
    }
    fn remove_brain(&mut self) {
        self.brains -= 1;
    }
    fn is_quitting(&self) -> bool {
        false
    }
    fn life_story_shot_hit(&mut self, _p: u64, _w: Option<u64>) {}
}

#[test]
fn npc2_mount_reclaim_and_health() {
    let mut e = Npc::default();
    assert_eq!(base_npc2::init_shared(&mut e, 200.0), 1.0, "max(1, start * multiplier)");
    let mut m = MountSlot::default();
    m.post_server_load(&mut e);
    assert_eq!(e.flags, [(0x2000, false)]);
    e.reclaim = Some((9, 2));
    m.post_server_load(&mut e);
    assert!(m.has_mount_reservation() && m.anchor_index == 2 && e.paused);
    m.destroy_shared(&mut e);
    assert_eq!((e.released.as_slice(), m, e.brains), (&[9u64][..], MountSlot::default(), 0));
}
