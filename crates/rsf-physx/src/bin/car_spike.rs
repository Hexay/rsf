//! `car-spike <carshapes.txt> <car id> <actor hex> [--steps N] [--mode M]`: the WheelCollider spike
//! (research/vehicles/car-sim.md § d3). Per VehicleFixedUpdate of the car in a CarShapesTap history
//! (RSF_TAP_CAR_PX_VEL=1), puts a shapeless body at vanilla's pose, mass frame and velocities, runs a
//! PxVehicleNoDrive built from the car's WheelColliders against the map's statics, and compares the
//! velocities it sets with the setLinearVelocity/setAngularVelocity Unity's vehicle update made, bit for bit.
//! Run from the checkout root (statics::MAP / LIBRARY / STRINGPOOL).

use rsf_physx::statics::{self, TerrainOpts, WorldSrc};
use rsf_physx::vehicle::Wheel;
use rsf_physx::{Body, SceneCfg, World};

#[derive(Default, Clone)]
struct UWheel {
    sm: f32,
    hit: Option<[f32; 7]>,
}

#[derive(Default, Clone)]
struct Step {
    gpose: [f32; 7],
    cmass: [f32; 7],
    mass: f32,
    it: [f32; 3],
    lv: [f32; 3],
    av: [f32; 3],
    wheels: Vec<UWheel>,
    set: Option<([f32; 3], [f32; 3])>,
    /// CarPhysics' AddForceAtPosition calls in this VehicleFixedUpdate: (force, torque), eFORCE.
    forces: Vec<([f32; 3], [f32; 3])>,
    /// Unity's PxVehicleWheels4DynData before this step's update (`vdyn`).
    dyn_words: Vec<u32>,
    /// body2World (q xyzw, p xyz) when Unity's vehicle update wrote the velocities (CarPxHook `b2w`).
    b2w_at_update: Option<([f32; 7], [f32; 7])>,
}

fn h(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap_or_else(|_| panic!("hex {s}")))
}

fn after<const N: usize>(t: &[&str], key: &str) -> [f32; N] {
    let i = t.iter().position(|x| *x == key).unwrap_or_else(|| panic!("no {key}"));
    std::array::from_fn(|k| h(t[i + 1 + k]))
}

/// q xyzw p xyz (PxTransform's layout in the dump) → p xyz q xyzw (the shim's).
fn pq(qp: [f32; 7]) -> [f32; 7] {
    [qp[4], qp[5], qp[6], qp[0], qp[1], qp[2], qp[3]]
}

struct WheelSetup {
    local: [f32; 3],
    radius: f32,
    mass: f32,
    dist: f32,
    spring: [f32; 3],
    damp: f32,
    sprung: f32,
}

fn parse(path: &str, car: &str, actor: &str) -> (Vec<WheelSetup>, Vec<Step>) {
    let text = std::fs::read_to_string(path).expect("history");
    let (mut setup, mut steps) = (Vec::new(), Vec::<Step>::new());
    let mut cur: Option<usize> = None;
    let mut in_init = false;
    let mut pending: Vec<([f32; 3], [f32; 3])> = Vec::new();
    for line in text.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            in_init = t[0] == "init" && t[1] == car;
            if t[0] == "fixed" && t[1] == car {
                steps.push(Step {
                    gpose: pq(after::<7>(&t, "gpose")),
                    cmass: pq(after::<7>(&t, "cmass")),
                    mass: after::<1>(&t, "mass")[0],
                    it: after::<3>(&t, "it"),
                    lv: after::<3>(&t, "lv"),
                    av: after::<3>(&t, "av"),
                    forces: std::mem::take(&mut pending),
                    ..Step::default()
                });
                cur = Some(steps.len() - 1);
            } else if t[0] == "fixed" || t[0] == "init" {
                cur = None;
            }
            if t[0] == "px" && t.get(2) == Some(&actor) && t[1] == "addForce" {
                pending.push((after::<3>(&t, "arg"), [0.0; 3]));
            } else if t[0] == "px" && t.get(2) == Some(&actor) && t[1] == "addTorque" {
                pending.last_mut().expect("torque after force").1 = after::<3>(&t, "arg");
            }
            if t[0] == "px" && t.get(2) == Some(&actor) && (t[1] == "setLinearVelocity" || t[1] == "setAngularVelocity") {
                let v = after::<3>(&t, "arg");
                if let Some(s) = steps.last_mut() {
                    if t.contains(&"b2w") {
                        s.b2w_at_update = Some((after::<7>(&t, "b2w"), after::<7>(&t, "cm")));
                    }
                    let set = s.set.get_or_insert(([0.0; 3], [0.0; 3]));
                    if t[1] == "setLinearVelocity" { set.0 = v } else { set.1 = v }
                }
            }
            continue;
        }
        if t[0] == "wp" && in_init {
            let s = after::<3>(&t, "spring");
            setup.push(WheelSetup {
                local: after::<3>(&t, "local"),
                radius: after::<1>(&t, "radius")[0],
                mass: after::<1>(&t, "mass")[0],
                dist: after::<1>(&t, "dist")[0],
                spring: s,
                damp: after::<1>(&t, "wdamp")[0],
                sprung: after::<1>(&t, "sst")[0],
            });
        } else if t[0] == "vdyn" && t.len() > 26 && let Some(i) = cur {
            steps[i].dyn_words = t[2..26].iter().map(|x| u32::from_str_radix(x, 16).unwrap_or(0)).collect();
        } else if t[0] == "w" && let Some(i) = cur {
            let hit = t.iter().position(|x| *x == "hit").map(|_| after::<7>(&t, "hit"));
            steps[i].wheels.push(UWheel { sm: after::<1>(&t, "sm")[0], hit });
        }
    }
    (setup, steps)
}

/// Unity's live PxVehicleWheels4SimData (the first block of 4 wheels) from CarWheelTap's actor scan: the `vmem s<i>`
/// dump whose word 64 is `mActor`; the sim data starts 28 words later (PxVehicleNoDrive's allocation, stock layout).
fn unity_inputs(path: &str, car: &str, actor: &str) -> Option<Vec<Wheel>> {
    let text = std::fs::read_to_string(path).ok()?;
    let a = u64::from_str_radix(actor, 16).ok()?;
    let mut cur = false;
    for line in text.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if !line.starts_with(' ') {
            cur = t.first() == Some(&"fixed") && t.get(1) == Some(&car);
            continue;
        }
        let b: Vec<u32> = if cur && t[0] == "vsim" && t.len() >= 2 + 236 {
            t[2..].iter().map(|x| u32::from_str_radix(x, 16).unwrap_or(0)).collect()
        } else if cur && t.len() >= 3 + 92 + 236 && t[0] == "vmem" && t[1].starts_with('s') {
            let w: Vec<u32> = t[3..].iter().map(|x| u32::from_str_radix(x, 16).unwrap_or(0)).collect();
            if u64::from(w[64]) | (u64::from(w[65]) << 32) != a {
                continue;
            }
            w[92..].to_vec()
        } else {
            continue;
        };
        // every hit holds the actor at word 64; the vehicle's is the one followed by sim data (wheel 0 travels −y)
        if b[161] != 0xbf80_0000 || b[48] == 0 {
            continue;
        }
        let f = |i: usize| f32::from_bits(b[i]);
        let v = |i: usize| [f(i), f(i + 1), f(i + 2)];
        return Some((0..4).map(|k| Wheel {
            spring: f(12 * k), damper: f(12 * k + 1), max_compression: f(12 * k + 2), max_droop: f(12 * k + 3), sprung_mass: f(12 * k + 4),
            radius: f(48 + 12 * k), width: f(48 + 12 * k + 1), mass: f(48 + 12 * k + 2), moi: f(48 + 12 * k + 3), damping: f(48 + 12 * k + 4),
            susp_dir: v(160 + 3 * k), susp_app: v(172 + 3 * k), tire_app: v(184 + 3 * k), centre: v(196 + 3 * k),
            layer_mask: u32::MAX,
        }).collect());
    }
    None
}

/// Unity's WheelCollider → PxVehicle (the guess under test): `center` is the wheel at full compression,
/// travel `dist` down the wheel's −up, rest at `targetPosition` (0 = full extension).
fn wheel(w: &WheelSetup, com: [f32; 3]) -> Wheel {
    let t = w.spring[2];
    let off = [w.local[0] - com[0], (w.local[1] - w.dist * (1.0 - t)) - com[1], w.local[2] - com[2]];
    let (max_compression, max_droop) = (w.dist * (1.0 - t), w.dist * t);
    let base = [off[0], off[1] - w.radius, off[2]];
    Wheel {
        radius: w.radius,
        width: 0.1,
        mass: w.mass,
        moi: 0.5 * w.mass * w.radius * w.radius,
        damping: w.damp,
        spring: w.spring[0],
        damper: w.spring[1],
        max_compression,
        max_droop,
        sprung_mass: w.sprung,
        centre: off,
        susp_dir: [0.0, -1.0, 0.0],
        susp_app: base,
        tire_app: base,
        layer_mask: u32::MAX,
    }
}

fn ulps(a: f32, b: f32) -> u64 {
    let k = |x: f32| { let i = x.to_bits() as i32; if i < 0 { i64::from(i32::MIN) - i64::from(i) } else { i64::from(i) } };
    (k(a) - k(b)).unsigned_abs()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let (path, car, actor) = (&args[1], &args[2], &args[3]);
    let limit: usize = opt("--steps").map_or(usize::MAX, |s| s.parse().unwrap());
    let mode: u32 = opt("--mode").map_or(0, |s| s.parse().unwrap());
    let (setup, steps) = parse(path, car, actor);
    eprintln!("{} wheels, {} steps, {} with a vehicle update", setup.len(), steps.len(), steps.iter().filter(|s| s.set.is_some()).count());
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for s in &steps {
        for a in 0..3 {
            (lo[a], hi[a]) = (lo[a].min(s.gpose[a] - 4.0), hi[a].max(s.gpose[a] + 4.0));
        }
    }
    let src = WorldSrc::load(statics::MAP, statics::LIBRARY, statics::STRINGPOOL).expect("world");
    let st = statics::region(&src, lo, hi, u32::MAX, TerrainOpts::default()).expect("statics");
    eprintln!("{} statics", st.len());
    let mut world = World::new(&SceneCfg::default()).expect("world");
    for a in &st {
        world.add_static(a.pose, &[a.shape()]).expect("static");
    }
    let s0 = &steps[0];
    let body = Body {
        mass: s0.mass,
        inertia: s0.it,
        com_pose: s0.cmass,
        linear_damping: 0.25,
        angular_damping: 1.5,
        sleep_threshold: 0.005,
        stabilization_threshold: 0.01 * 10.0 * 10.0,
        pos_iters: 6,
        vel_iters: 1,
        body_flags: 0,
        lin_vel: s0.lv,
        ang_vel: s0.av,
        ..Body::kinematic()
    };
    let id = world.add_dynamic(s0.gpose, &[], &body).expect("body");
    let mut wheels: Vec<Wheel> = setup.iter().map(|w| wheel(w, [s0.cmass[0], s0.cmass[1], s0.cmass[2]])).collect();
    if let Some(u) = unity_inputs(path, car, actor) {
        for (k, (o, u)) in wheels.iter().zip(&u).enumerate() {
            let d = |a: f32, b: f32| ulps(a, b);
            eprintln!("wheel {k} ours vs unity ulp: centre {:?} app {:?} sprung {} comp {} droop {}",
                (0..3).map(|i| d(o.centre[i], u.centre[i])).collect::<Vec<_>>(), (0..3).map(|i| d(o.susp_app[i], u.susp_app[i])).collect::<Vec<_>>(),
                d(o.sprung_mass, u.sprung_mass), d(o.max_compression, u.max_compression), d(o.max_droop, u.max_droop));
        }
        if args.iter().any(|a| a == "--unity-inputs") {
            wheels = u;
        }
    }
    let mut veh = world.vehicle(id, &wheels, 0, mode).expect("vehicle");
    let dt = 0.0625;
    let (mut exact, mut n) = (0, 0);
    let full = args.iter().any(|a| a == "--full");
    let verbose = args.iter().any(|a| a == "--verbose");
    let unity_hits = args.iter().any(|a| a == "--unity-hits");
    let seed_dyn = args.iter().any(|a| a == "--seed-dyn");
    let b2w = args.iter().any(|a| a == "--b2w");
    let b2a = args.iter().any(|a| a == "--b2a");
    for (k, s) in steps.iter().enumerate().take(limit) {
        world.set_body_pose(id, s.gpose, false);
        world.set_velocity(id, s.lv, s.av);
        // --b2w: Unity's body2World/body2Actor at the update; --b2a also the latter
        if b2w && let Some((b, a)) = s.b2w_at_update {
            world.set_body2world(id, b, b2a.then_some(a));
        }
        // --seed-dyn: Unity's wheel state (jounces = this update's prevJounces) instead of ours
        if seed_dyn && !s.dyn_words.is_empty() {
            veh.seed_dyn(&s.dyn_words);
        }
        if full {
            for (f, t) in &s.forces {
                world.add_force_torque(id, *f, *t, 0);
            }
        }
        // --unity-hits: the next dump's GetGroundHit (this update's query) in place of our raycast's point/normal
        let hits: Option<Vec<Option<([f32; 3], [f32; 3])>>> = unity_hits.then(|| {
            steps.get(k + 1).map_or(Vec::new(), |x| x.wheels.iter().map(|w| w.hit.map(|h| ([h[0], h[1], h[2]], [h[3], h[4], h[5]]))).collect())
        });
        let (vo, out) = world.vehicle_step(&mut veh, dt, [0.0, -9.81, 0.0], hits.as_deref());
        if full && let Some(next) = steps.get(k + 1) {
            world.step(dt);
            let st = world.state(id);
            let ours = [st.p[0], st.p[1], st.p[2], st.q[0], st.q[1], st.q[2], st.q[3]];
            let dp: u64 = (0..7).map(|a| ulps(ours[a], next.gpose[a])).max().unwrap();
            let dv: u64 = (0..3).map(|a| ulps(st.v[a], next.lv[a]).max(ulps(st.w[a], next.av[a]))).max().unwrap();
            println!("step {k} -> {} pose {dp} vel {dv} ulp  forces {}  y {} / {}", k + 1, s.forces.len(), st.p[1], next.gpose[1]);
        }
        let Some((ulv, uav)) = s.set else { continue };
        n += 1;
        let dl: u64 = (0..3).map(|a| ulps(vo.lin_vel[a], ulv[a])).max().unwrap();
        let da: u64 = (0..3).map(|a| ulps(vo.ang_vel[a], uav[a])).max().unwrap();
        exact += usize::from(dl == 0 && da == 0);
        // GetGroundHit reports the previous simulate's update: compare with the next dump's wheels.
        let later = steps.get(k + 1).map_or(&s.wheels, |x| &x.wheels);
        let wl: Vec<String> = out.iter().zip(later).map(|(o, u)| match u.hit {
            Some(x) if verbose => format!("{}:{}/{} j {} y {}/{}", u8::from(o.in_air == 0), o.spring_force, x[6], o.jounce, o.point[1], x[1]),
            Some(x) => format!("{}:{}f/{}p", u8::from(o.in_air == 0), ulps(o.spring_force, x[6]), (0..3).map(|a| ulps(o.point[a], x[a])).max().unwrap()),
            None => format!("{}:-", u8::from(o.in_air == 0)),
        }).collect();
        let sm: Vec<f32> = s.wheels.iter().map(|w| w.sm).collect();
        println!("step {k} lv {dl} av {da} ulp  v {:?} unity {:?}  wheels {} sm {sm:?}", vo.lin_vel, ulv, wl.join(" "));
    }
    println!("exact {exact}/{n}");
}
