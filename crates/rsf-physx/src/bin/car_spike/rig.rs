//! One simulated body of the capture (a car, a ram, a ram's door): its actor, vehicle and Unity's steps.

use rsf_physx::joints::Raw;
use rsf_physx::vehicle::Vehicle;
use rsf_physx::{Body, Shape, World};

use crate::parse::{Step, WheelSetup, parse};
use crate::{Seed, wheels_at};

pub struct Rig {
    pub name: String,
    pub id: u32,
    pub veh: Vehicle,
    pub steps: Vec<Step>,
    pub setup: Vec<WheelSetup>,
    pub wheels: Vec<rsf_physx::vehicle::Wheel>,
}

/// The actor's Rigidbody at its first step (mass frame, drag as dumped) with the scene's iteration counts.
pub fn body(s0: &Step, stab: f32, pos_iters: u32, vel_iters: u32) -> Body {
    Body {
        mass: s0.mass,
        inertia: s0.it,
        com_pose: s0.cmass,
        linear_damping: s0.damp[0],
        angular_damping: s0.damp[1],
        sleep_threshold: 0.005,
        stabilization_threshold: stab,
        pos_iters,
        vel_iters,
        body_flags: 0,
        lin_vel: s0.lv,
        ang_vel: s0.av,
        ..Body::kinematic()
    }
}

/// SPIKE_WORLD="id:actor ...": other awake cars of the capture, created first in that order (Unity spawned them
/// earlier); their vehicle constraints share the ram's solver batches (wheelcollider.md § Solve order).
pub fn world_cars() -> Vec<(String, String)> {
    std::env::var("SPIKE_WORLD").unwrap_or_default().split_whitespace()
        .map(|s| s.split_once(':').map(|(a, b)| (a.to_owned(), b.to_owned())).expect("SPIKE_WORLD id:actor"))
        .collect()
}

/// `--door <id> <actor>`: the car (a ram) and its door as two bodies, each with its vehicle, joined by Unity's D6
/// joint (`--flags N`: its PxConstraintFlags), stepped from Unity's state each step; prints both bodies' ulps.
pub fn run_pair(world: &mut World, path: &str, car: (&str, &str), door: (&str, &str), seed: &Seed, flags: Option<u16>, limit: usize, with_shapes: bool, body_of: impl Fn(&Step) -> Body) {
    // SPIKE_FRICTION="static dynamic combine": the bodies' material (materials aren't dumped)
    let fr: Option<(f32, f32, u32)> = std::env::var("SPIKE_FRICTION").ok().map(|s| {
        let v: Vec<&str> = s.split_whitespace().collect();
        (v[0].parse().unwrap(), v[1].parse().unwrap(), v[2].parse().unwrap())
    });
    let own = |id: &str, upto: Option<u32>| {
        let mut v = if with_shapes { crate::parse::shapes(path, id, upto) } else { Vec::new() };
        if let Some((s, d, c)) = fr {
            for sh in &mut v {
                (sh.static_friction, sh.dynamic_friction, sh.friction_combine) = (s, d, c);
            }
        }
        v
    };
    let world_cars = world_cars();
    let ram_frame = parse(path, car.0, car.1).1[0].frame;
    let mut others: Vec<Rig> = world_cars.iter()
        .map(|(id, actor)| {
            let shapes = own(id, Some(ram_frame));
            eprintln!("world car {id}: {} shapes", shapes.len());
            Rig::new(world, path, id, actor, &shapes, Some(ram_frame), &body_of)
        })
        .collect();
    let (cs, ds) = (own(car.0, None), own(door.0, None));
    eprintln!("shapes: {} car, {} door", cs.len(), ds.len());
    let mut rigs = [
        Rig::new(world, path, car.0, car.1, &cs, None, &body_of),
        Rig::new(world, path, door.0, door.1, &ds, None, &body_of),
    ];
    let (at, mut d6, ucon) = crate::parse::d6_joint(path, car.0).expect("no `joint d6` + `jcon` lines");
    if let Some(f) = flags {
        d6.flags = f;
    }
    eprintln!("joint from step {at}: {} data words, flags {:#x}, break {} {}", d6.data.len(), d6.flags, d6.break_force, d6.break_torque);
    let joint = world.d6_joint(rigs[1].id, Some(rigs[0].id), &d6).expect("joint");
    let back = joint.raw(Raw::Data, d6.data.len());
    eprintln!("joint data readback: {}/{} words equal", back.iter().zip(&d6.data).filter(|(a, b)| a == b).count(), d6.data.len());
    // non-pointer words of the NpConstraint that differ from Unity's
    let ours = joint.raw(Raw::Constraint, ucon.len());
    let diff: Vec<String> = (0..ucon.len()).filter(|&i| ours[i] != ucon[i] && ours[i] >> 16 != 0x7fff && ucon[i] >> 16 != 0x7fff && ucon[i] >> 8 != 0x77)
        .map(|i| format!("{i}:{:08x}/{:08x}", ours[i], ucon[i])).collect();
    eprintln!("NpConstraint words ours/unity: {}", diff.join(" "));
    // SPIKE_VEH_AFTER=<rig indices>: those rigs' vehicles made again after the joint, in that order (island edge order)
    if let Ok(order) = std::env::var("SPIKE_VEH_AFTER") {
        for i in order.chars().filter_map(|c| c.to_digit(10)) {
            let r = &mut rigs[i as usize];
            r.veh = world.vehicle(r.id, &r.wheels, 0, 0).expect("vehicle");
        }
    }
    let dt = 0.0625;
    let (mut exact, mut n) = (0, 0);
    for k in 0..rigs[0].steps.len().min(rigs[1].steps.len()).min(limit) {
        for r in others.iter_mut().chain(&mut rigs) {
            r.update(world, seed, k, dt);
        }
        world.step(dt);
        let res: Vec<Option<(u64, u64)>> = rigs.iter().map(|r| r.after(world, k)).collect();
        let [Some((rp, rv)), Some((dp, dv))] = res[..] else { break };
        n += 1;
        exact += usize::from(rv == 0 && dv == 0);
        let wl: Vec<String> = others.iter().map(|r| format!("{} {}", r.name, r.after(world, k).map_or("-".into(), |(_, v)| v.to_string()))).collect();
        println!("step {k} -> {}  {} pose {rp} vel {rv}  {} pose {dp} vel {dv} ulp  world vel {}", k + 1, rigs[0].name, rigs[1].name, wl.join(" "));
        if std::env::var("SPIKE_VERBOSE").is_ok() {
            for r in others.iter().chain(&rigs) {
                let Some(next) = r.steps.get(k + 1) else { continue };
                let (st, (wc, swc, _, _)) = (world.state(r.id), world.body_sleep(r.id));
                println!("  {} v {:?} / {:?}  w {:?} / {:?}  wake {wc} {swc} unity sleep {}", r.name, st.v, next.lv, st.w, next.av, u8::from(next.sleep));
            }
        }
    }
    println!("exact {exact}/{n} (both bodies' velocities)");
    drop(joint);
    std::io::Write::flush(&mut std::io::stdout()).ok();
}

impl Rig {
    /// `car`'s steps (from frame `from` on) and wheels from the history at `path` (its actor `actor`), added to
    /// `world` with `shapes`.
    pub fn new(world: &mut World, path: &str, car: &str, actor: &str, shapes: &[Shape], from: Option<u32>, body_of: impl Fn(&Step) -> Body) -> Rig {
        let (setup, mut steps) = parse(path, car, actor);
        if let Some(f) = from {
            let off = steps.iter().position(|s| s.frame == f).unwrap_or_else(|| panic!("{car}: no step at frame {f}"));
            steps.drain(..off);
        }
        eprintln!("{car}: {} wheels, {} steps, {} with a vehicle update", setup.len(), steps.len(), steps.iter().filter(|s| s.set.is_some()).count());
        let wheels = wheels_at(&setup, &steps[0]);
        let id = world.add_dynamic(steps[0].gpose, shapes, &body_of(&steps[0])).expect("body");
        // SPIKE_REBUILD=N: the vehicle created and released N times first (constraint ids come back from a free list)
        let rebuild: usize = std::env::var("SPIKE_REBUILD").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
        for _ in 0..rebuild {
            drop(world.vehicle(id, &wheels, 0, 0).expect("vehicle"));
        }
        // SPIKE_RECYCLE (1: the ram and door; else the listed ids): the vehicle built from recycled constraint ids;
        // see research/vehicles/wheelcollider.md § Solve order
        let recycle = std::env::var("SPIKE_RECYCLE").is_ok_and(|v| if v == "1" { from.is_none() } else { v.split_whitespace().any(|x| x == car) });
        let held = recycle.then(|| {
            let (freed, held) = (world.vehicle(id, &wheels, 0, 0).expect("vehicle"), world.vehicle(id, &wheels, 0, 0).expect("vehicle"));
            drop(freed);
            world.step(0.0625);
            held
        });
        let veh = world.vehicle(id, &wheels, 0, 0).expect("vehicle");
        drop(held);
        Rig { name: car.to_owned(), id, veh, steps, setup, wheels }
    }

    /// Unity's step `k` onto the body, then its vehicle update; false past the capture.
    pub fn update(&mut self, world: &mut World, seed: &Seed, k: usize, dt: f32) -> bool {
        let Some(s) = self.steps.get(k) else { return false };
        if s.sleep {
            return true;
        }
        Seed { wheels: self.setup.len(), ..*seed }.load(world, self.id, &mut self.veh, s);
        world.vehicle_step(&mut self.veh, dt, [0.0, -9.81, 0.0], None);
        // CarPhysics.FixedUpdate's scripted rBody.Sleep() (the next dump's sleep flag); see wheelcollider.md § Solve order
        // TODO(exact): Unity's body still moves by the vehicle's velocity write in that step; ours is zeroed first
        if self.steps.get(k + 1).is_some_and(|n| n.sleep) {
            world.sleep(self.id);
        }
        true
    }

    /// After the scene step from `k`: (pose, velocity) ulps against Unity's step `k + 1`.
    pub fn after(&self, world: &World, k: usize) -> Option<(u64, u64)> {
        let next = self.steps.get(k + 1)?;
        let st = world.state(self.id);
        let ours = [st.p[0], st.p[1], st.p[2], st.q[0], st.q[1], st.q[2], st.q[3]];
        let dp = (0..7).map(|a| crate::ulps(ours[a], next.gpose[a])).max().unwrap();
        let dv = (0..3).map(|a| crate::ulps(st.v[a], next.lv[a]).max(crate::ulps(st.w[a], next.av[a]))).max().unwrap();
        Some((dp, dv))
    }
}
