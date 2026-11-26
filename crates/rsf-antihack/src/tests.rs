use rsf_physics::game::GamePhysics;
use rsf_physics::layers::layer;
use rsf_physics::{Collider, Geom, Obb, PhysicsWorld, Quat, Terrain, Vec3, v3};

use crate::*;

/// Flat terrain (~10 m) and a 2 m wall box at x = 20.
fn world() -> PhysicsWorld {
    let data = vec![16_711i16; 65 * 65];
    let terrain = Terrain::new(1000, data.clone(), &data).unwrap_or_else(|| panic!("terrain"));
    let wall = Collider {
        geom: Geom::Box(Obb {
            center: v3(20.0, 10.0, 0.0),
            rotation: Quat::IDENTITY,
            half: v3(0.5, 5.0, 5.0),
        }),
        layer: layer::WORLD,
        owner: 0,
        px: None,
    };
    PhysicsWorld::new(Some(terrain), vec![wall])
}

struct Sim {
    cfg: Config,
    world: PhysicsWorld,
    state: AntiHackState,
    pos: Vec3,
    now: f32,
}

impl Sim {
    fn new() -> Sim {
        let world = world();
        let pos = v3(0.0, world.terrain_height(0.0, 0.0), 0.0);
        Sim {
            cfg: Config::default(),
            state: AntiHackState::new(pos),
            world,
            pos,
            now: 100.0,
        }
    }

    /// One 1/32 s server frame carrying one tick at `to`.
    fn step(&mut self, to: Vec3) -> (Receipt, Outcome) {
        let dt = 1.0 / 32.0;
        self.now += dt;
        self.state.advance(dt);
        let r = self
            .state
            .receive_tick(&self.cfg, &TickInput::at(to), self.now);
        let game = GamePhysics::new(&self.world);
        let out = self.state.finalize(
            &self.cfg,
            &game,
            &OceanOnly,
            &MoveContext::default(),
            self.pos,
            self.now,
        );
        self.pos = out.position;
        (r, out)
    }

    fn ground(&self, x: f32, z: f32) -> Vec3 {
        v3(x, self.world.terrain_height(x, z), z)
    }
}

#[test]
fn walking_pace_on_flat_ground_is_accepted() {
    let mut s = Sim::new();
    for i in 1..=96 {
        let to = s.ground(i as f32 * 2.7 / 32.0, 0.0);
        let (r, out) = s.step(to);
        assert_eq!(r, Receipt::Added);
        assert_eq!(out.change, PositionChange::Valid, "tick {i}");
    }
    assert!(s.state.enforce(&s.cfg).is_none());
}

#[test]
fn running_at_twice_sprint_speed_trips_speedhack() {
    let mut s = Sim::new();
    let mut tripped = None;
    for i in 1..=64 {
        let to = s.ground(s.pos.x + 11.0 / 32.0, 0.0);
        let (_, out) = s.step(to);
        if out.change == PositionChange::Invalid {
            tripped = Some((i, out));
            break;
        }
    }
    let (i, out) = tripped.unwrap_or_else(|| panic!("never flagged"));
    assert!(
        i > 3,
        "the 2 m forgiveness absorbs the first ticks, flagged at {i}"
    );
    assert_eq!(out.violations[0].kind, AntiHackType::SpeedHack);
    assert_eq!(out.forces[0].rpc, ForceRpc::PositionToParentOffset);
}

#[test]
fn one_long_tick_is_rejected_on_receipt() {
    let mut s = Sim::new();
    let start = s.pos;
    let (r, out) = s.step(s.ground(1.5, 0.0));
    assert_eq!(
        r,
        Receipt::Rejected {
            force_to: start,
            too_far: true
        }
    );
    assert_eq!(out.change, PositionChange::Same);
}

#[test]
fn walking_through_a_wall_is_noclip() {
    let mut s = Sim::new();
    s.pos = s.ground(19.0, 0.0);
    s.state = AntiHackState::new(s.pos);
    let mut hit = None;
    for _ in 0..30 {
        let (_, out) = s.step(s.ground(s.pos.x + 0.08, 0.0));
        if out.change == PositionChange::Invalid {
            hit = Some(out);
            break;
        }
    }
    let out = hit.unwrap_or_else(|| panic!("walked through"));
    assert_eq!(out.violations[0].kind, AntiHackType::NoClip);
    assert!(s.pos.x < 19.6, "held outside the wall at {:?}", s.pos);
}

/// An entity whose colliders exclude the player layer (`excludeLayers` bit 12).
struct ExcludesPlayer;

impl crate::env::Env for ExcludesPlayer {
    fn collider_excludes(&self, owner: rsf_physics::shape::Owner, _layer: u8, layers: i32) -> bool {
        owner == 5 && layers == 0x1000
    }
}

#[test]
fn an_entity_collider_excluding_the_player_layer_never_blocks() {
    let wall = Collider {
        geom: Geom::Box(Obb { center: v3(0.0, 1.0, 0.0), rotation: Quat::IDENTITY, half: v3(0.5, 1.0, 2.0) }),
        layer: layer::DEPLOYED,
        owner: 5,
        px: None,
    };
    let world = PhysicsWorld::new(None, vec![wall]);
    let game = GamePhysics::new(&world);
    let cfg = Config::default();
    let (from, to) = (v3(-2.0, 0.1, 0.0), v3(2.0, 0.1, 0.0));
    assert!(crate::noclip::test_no_clipping(&cfg, &game, &OceanOnly, from, to).is_some());
    assert!(crate::noclip::test_no_clipping(&cfg, &game, &ExcludesPlayer, from, to).is_none());
}

#[test]
fn a_static_collider_excluding_the_player_layer_never_blocks() {
    let wall = Collider {
        geom: Geom::Box(Obb { center: v3(0.0, 1.0, 0.0), rotation: Quat::IDENTITY, half: v3(0.5, 1.0, 2.0) }),
        layer: layer::WORLD,
        owner: 0,
        px: None,
    };
    let mut world = PhysicsWorld::new(None, vec![wall]);
    let cfg = Config::default();
    let (from, to) = (v3(-2.0, 0.1, 0.0), v3(2.0, 0.1, 0.0));
    assert!(crate::noclip::test_no_clipping(&cfg, &GamePhysics::new(&world), &OceanOnly, from, to).is_some());
    world.set_static_excludes(0, 0x1000);
    assert!(crate::noclip::test_no_clipping(&cfg, &GamePhysics::new(&world), &OceanOnly, from, to).is_none());
}

#[test]
fn climbing_into_the_air_is_flyhack() {
    let mut s = Sim::new();
    let mut hit = None;
    for i in 1..=200 {
        let to = s.pos + Vec3::UP * 0.2;
        let (_, out) = s.step(to);
        if out.change == PositionChange::Invalid {
            hit = Some((i, out));
            break;
        }
    }
    let (_, out) = hit.unwrap_or_else(|| panic!("flew away"));
    assert_eq!(out.violations[0].kind, AntiHackType::FlyHack);
    assert!(s.state.fly.is_in_air);
}

#[test]
fn a_violation_over_the_limit_is_enforced() {
    let mut s = Sim::new();
    s.state.add_violation(&OceanOnly, AntiHackType::FlyHack, 150.0, None, 1.0);
    let kick = s.state.enforce(&s.cfg).map(|k| k.reason());
    assert_eq!(kick.as_deref(), Some("FlyHack Violation Level 150"));
}

/// Vanilla's text (out/botfarm/hunt-10/s28/vanilla.log), with a fractional level as Mono's G7.
#[test]
fn enforcement_and_terrain_text_print_floats_as_mono() {
    let k = crate::Enforcement { kind: AntiHackType::InsideTerrain, level: 200.0 };
    assert_eq!(k.reason(), "InsideTerrain Violation Level 200");
    assert_eq!(k.message(), "Enforcing (violation of 200)");
    let k = crate::Enforcement { kind: AntiHackType::FlyHack, level: 104.347_83 };
    assert_eq!(k.reason(), "FlyHack Violation Level 104.3478");
    let t = crate::InsideTerrain { y: 0.0, mesh_height: 31.0993, height: 31.099_32 };
    assert_eq!(t.log_line(), "player pos: 0 meshHeight:31.0993 terrainHeight: 31.09932");
}

struct Cancels;
impl crate::env::Env for Cancels {
    fn on_violation(&self, _kind: AntiHackType, _amount: f32) -> bool {
        true
    }
}

#[test]
fn a_cancelled_violation_changes_nothing() {
    let mut s = Sim::new();
    let before = s.state.clone();
    assert!(s.state.add_violation(&Cancels, AntiHackType::FlyHack, 150.0, None, 1.0).is_none());
    assert_eq!(s.state.enforce(&s.cfg), None);
    assert_eq!(s.state.player.violation_level, before.player.violation_level);
}

#[test]
fn below_both_terrain_surfaces_is_inside_terrain() {
    let s = Sim::new();
    let game = GamePhysics::new(&s.world);
    let mut st = s.state.clone();
    let under = s.pos - Vec3::UP;
    let v = st.terrain_check(&s.cfg, &game, &OceanOnly, under, 1.0);
    assert_eq!(
        v.and_then(|v| v.violation).map(|v| v.kind),
        Some(AntiHackType::InsideTerrain)
    );
    assert!(
        st.terrain_check(&s.cfg, &game, &OceanOnly, s.pos, 1.0)
            .is_none()
    );
}

#[test]
fn convar_text_applies_and_diffs() {
    let mut c = Config::default();
    let bad = c.apply(|k| match k {
        "antihack.noclip_margin" => Some("0.2".into()),
        "antihack.terrain_kill" => Some("false".into()),
        "antihack.maxviolation" => Some("x".into()),
        _ => None,
    });
    assert_eq!(bad, ["maxviolation"]);
    assert_eq!(c.diff(&Config::default()).len(), 2);
}

#[test]
fn curve_steps_cover_the_path_in_order() {
    let p = path::TickPath::from_points(&[Vec3::ZERO, v3(1.0, 0.0, 0.0), v3(2.0, 0.0, 0.0)]);
    let steps = p.curve(15, 0.1);
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0].0, Vec3::ZERO);
    assert_eq!(steps[1].1, v3(2.0, 0.0, 0.0));
}
