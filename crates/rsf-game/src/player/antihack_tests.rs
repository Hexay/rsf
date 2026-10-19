//! The prediction replayed through rsf-antihack (the server's movement checks) over the same
//! physics world: walking, sprinting, crouching and jumping on flat ground and on steep slopes
//! must never be rejected.

use super::collide::RADIUS;
use super::movement::{Body, Intent, advance_body};
use rsf_antihack::{AntiHackState, Config, MoveContext, OceanOnly, Receipt, TickInput};
use rsf_physics::game::GamePhysics;
use rsf_physics::terrain::SHORT_2_FLOAT;
use rsf_physics::{PhysicsWorld, Terrain, Vec3, v3};

const RES: usize = 129;
const SIZE: u32 = 256;
const FRAME: f32 = 1.0 / 60.0;

fn world(h: impl Fn(f32, f32) -> f32) -> PhysicsWorld {
    let spacing = SIZE as f32 / (RES - 1) as f32;
    let mut v = Vec::with_capacity(RES * RES);
    for row in 0..RES {
        for col in 0..RES {
            let x = col as f32 * spacing - SIZE as f32 / 2.0;
            let z = row as f32 * spacing - SIZE as f32 / 2.0;
            v.push(((h(x, z) + 500.0) / (1000.0 * SHORT_2_FLOAT)).round() as i16);
        }
    }
    let Some(t) = Terrain::new(SIZE, v.clone(), &v) else {
        panic!("bad test terrain")
    };
    PhysicsWorld::new(Some(t), Vec::new())
}

/// Frames at 60 Hz, a tick every second frame, a server finalize after every tick.
struct Session<'w> {
    world: &'w PhysicsWorld,
    cfg: Config,
    ah: AntiHackState,
    body: Body,
    server: Vec3,
    now: f32,
    frame: u32,
    rejected: Vec<String>,
}

impl<'w> Session<'w> {
    fn new(world: &'w PhysicsWorld, feet: Vec3) -> Self {
        let mut body = Body::at(feet);
        advance_body(world, &mut body, &Intent::default(), FRAME);
        Self {
            world,
            cfg: Config::default(),
            ah: AntiHackState::new(body.feet),
            server: body.feet,
            body,
            now: 0.0,
            frame: 0,
            rejected: Vec::new(),
        }
    }

    fn run(&mut self, intent: Intent, seconds: f32) {
        for i in 0..(seconds / FRAME) as u32 {
            let mut intent = intent;
            intent.jump &= i == 0;
            advance_body(self.world, &mut self.body, &intent, FRAME);
            self.now += FRAME;
            self.frame += 1;
            if self.frame.is_multiple_of(2) {
                self.tick(&intent);
            }
        }
    }

    fn tick(&mut self, intent: &Intent) {
        let b = self.body;
        let mut input = TickInput::at(b.feet);
        input.eye_pos = b.feet + Vec3::UP * (1.5 - 0.6 * b.ducking);
        if let Receipt::Rejected { force_to, .. } =
            self.ah.receive_tick(&self.cfg, &input, self.now)
        {
            self.rejected
                .push(format!("receipt at {:?} -> {force_to:?}", b.feet));
        }
        self.ah.advance(2.0 * FRAME);
        let ctx = MoveContext {
            model_flags: b.model_flags(intent.sprinting(&b)),
            ducking: b.ducking,
            ..MoveContext::default()
        };
        let game = GamePhysics::new(self.world);
        let out = self
            .ah
            .finalize(&self.cfg, &game, &OceanOnly, &ctx, self.server, self.now);
        self.server = out.position;
        if !out.forces.is_empty() || !out.violations.is_empty() {
            self.rejected.push(format!(
                "finalize at {:?}: {:?} {:?}",
                b.feet, out.forces, out.violations
            ));
        }
    }
}

fn walk(yaw: f32, sprint: bool, crouch: bool) -> Intent {
    Intent {
        axes: [0.0, 1.0],
        yaw,
        sprint,
        crouch,
        jump: false,
    }
}

fn assert_clean(s: &Session) {
    assert!(
        s.rejected.is_empty(),
        "{} rejections, first: {:?}",
        s.rejected.len(),
        s.rejected.first()
    );
}

#[test]
fn flat_ground_square_with_sprint_crouch_and_jumps_passes_antihack() {
    let w = world(|_, _| 0.0);
    let mut s = Session::new(&w, v3(0.0, 0.0, 0.0));
    s.run(walk(0.0, false, false), 3.0);
    s.run(walk(90.0, true, false), 3.0);
    s.run(walk(180.0, false, true), 3.0);
    s.run(
        Intent {
            jump: true,
            ..walk(270.0, true, false)
        },
        1.0,
    );
    s.run(
        Intent {
            jump: true,
            ..Intent::default()
        },
        1.0,
    );
    assert_clean(&s);
    assert!(
        (s.server - s.body.feet).length() < 1e-4,
        "server {:?} body {:?}",
        s.server,
        s.body
    );
}

/// The live run's hill on map 1000/12345 (spawn 20,12: south uphill, then north downhill), over
/// the real terrain and colliders. `cargo test -p rsf-game --release -- --ignored real_map`.
#[test]
#[ignore = "needs out/m2 map and out/physics colliders"]
fn real_map_hill_passes_antihack() {
    let map = match std::fs::read("../../out/m2/proceduralmap.1000.12345.289.map") {
        Ok(b) => rustmap_format::parse(&b).unwrap_or_else(|e| panic!("map: {e:?}")),
        Err(e) => panic!("map: {e}"),
    };
    let mut failed = Vec::new();
    for colliders in [None, Some("../../out/physics/25675327/colliders.bin")] {
        let phys = crate::physics::load_physics(&map, colliders.map(std::path::Path::new))
            .unwrap_or_else(|e| panic!("{e}"));
        let w = &phys.world;
        let on_ground = |x: f32, z: f32| {
            let top = v3(x, 200.0, z);
            match w.raycast(top, -Vec3::UP, 400.0, &super::collide::MOVEMENT) {
                Some(g) => g.point + Vec3::UP * 0.05,
                None => panic!("no ground at {x},{z}"),
            }
        };
        let mut s = Session::new(w, on_ground(20.0, 12.0));
        s.run(walk(180.0, true, false), 4.0);
        s.run(walk(0.0, false, false), 4.0);
        s.run(walk(0.0, true, false), 3.0);
        // Along the foot of the cliff rocks (z ~ 28), where the live run was corrected.
        for i in 0..8 {
            let x = 8.0 + 2.0 * i as f32;
            let mut s2 = Session::new(w, on_ground(x, 24.8));
            if !super::collide::noclip_clear(w, s2.body.feet) {
                // Dropped into a rock: the server would reject every move from here too.
                continue;
            }
            s2.run(walk(10.0 * i as f32 - 40.0, false, false), 2.0);
            s2.run(walk(300.0, false, false), 4.0);
            s2.run(walk(90.0, true, false), 6.0);
            s2.run(walk(0.0, false, false), 4.0);
            s.rejected.extend(s2.rejected);
        }
        println!("colliders {colliders:?}: {} rejections", s.rejected.len());
        if let Some(first) = s.rejected.first() {
            failed.push(format!(
                "{colliders:?}: {} rejections, first {first}",
                s.rejected.len()
            ));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn steep_slopes_up_down_and_across_pass_antihack() {
    // 45 degrees along x: the slope that rejected every tick with the feet on the ground.
    let w = world(|x, _| x);
    let mut s = Session::new(&w, v3(-20.0, -20.0 + RADIUS, 0.0));
    s.run(walk(90.0, true, false), 4.0);
    s.run(walk(270.0, true, false), 4.0);
    s.run(walk(0.0, false, false), 3.0);
    s.run(
        Intent {
            jump: true,
            ..walk(90.0, false, false)
        },
        1.0,
    );
    s.run(walk(270.0, false, true), 3.0);
    assert_clean(&s);
    assert!(s.body.grounded, "{:?}", s.body);
}
