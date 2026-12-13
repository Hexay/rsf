//! `car-spike <carshapes.txt> <car id> <actor hex> [--steps N] [--mode M]`: the WheelCollider spike
//! (research/vehicles/wheelcollider.md). Per VehicleFixedUpdate of the car in a CarShapesTap history
//! (RSF_TAP_CAR_PX_VEL=1), puts a shapeless body at vanilla's pose, mass frame and velocities, runs a
//! PxVehicleNoDrive built from the car's WheelColliders against the map's statics, and compares the
//! velocities it sets with the setLinearVelocity/setAngularVelocity Unity's vehicle update made, bit for bit.
//! Run from the checkout root (statics::MAP / LIBRARY / STRINGPOOL).

mod parse;
mod rig;

use parse::{Step, WheelSetup, layers, parse, shapes, unity_inputs};
use rsf_physx::dropped;
use rsf_physics::{Quat, v3};
use rsf_physx::statics::{self, TerrainOpts, WorldSrc};
use rsf_physx::vehicle::{Vehicle, Wheel, sprung_masses};
use rsf_physx::{Body, SceneCfg, World};
use rsf_unity::unity::transform::Local;
use rsf_unity::unity::wheel::{WheelSettings, suspension_frame};

/// The car root at `s`'s Transform (scale one) and the chassis' Shared/WheelColliders levels (identity; truth
/// carbodies.json) above the wheel.
/// What of Unity's step state goes onto a body and its vehicle before the update.
#[derive(Clone, Copy)]
struct Seed {
    b2w: bool,
    b2a: bool,
    seed_dyn: bool,
    full: bool,
    wheels: usize,
}

impl Seed {
    fn load(&self, world: &mut World, id: u32, veh: &mut Vehicle, s: &Step) {
        world.set_body_pose(id, s.gpose, false);
        world.set_velocity(id, s.lv, s.av);
        // --b2w: Unity's body2World at the update; --b2a also its body2Actor
        if self.b2w && let Some((b, a)) = s.b2w_at_update {
            world.set_body2world(id, b, self.b2a.then_some(a));
        }
        // --seed-dyn: Unity's wheel state (jounces = this update's prevJounces) instead of ours
        if self.seed_dyn && !s.dyn_words.is_empty() {
            veh.seed_dyn(&s.dyn_words[..24]);
        }
        if s.wheels.len() == self.wheels {
            veh.controls(&s.wheels.iter().map(|w| (w.torque[0], w.torque[1], w.torque[2].to_radians())).collect::<Vec<_>>());
        }
        if self.full {
            for (f, t) in &s.forces {
                world.add_force_torque(id, *f, *t, 0);
            }
        }
    }
}

fn chains(w: &WheelSetup, s: &Step) -> (Vec<Local>, Vec<Local>) {
    let q = |r: [f32; 4]| Quat { x: r[0], y: r[1], z: r[2], w: r[3] };
    let root = Local { position: v3(s.tf[0], s.tf[1], s.tf[2]), rotation: q([s.tf[3], s.tf[4], s.tf[5], s.tf[6]]), scale: v3(1.0, 1.0, 1.0) };
    let level = |p: [f32; 3], r: [f32; 4]| Local { position: v3(p[0], p[1], p[2]), rotation: q(r), scale: v3(1.0, 1.0, 1.0) };
    let shared = level([0.0; 3], [0.0, 0.0, 0.0, 1.0]);
    let colliders = level([0.0; 3], [-0.0, -0.0, -0.0, 1.0]);
    (vec![root, shared, colliders, level(w.local, w.rot)], vec![root])
}

/// Unity's WheelCollider → PxVehicle mapping (research/vehicles/wheelcollider.md § Unity's live sim data), its
/// frame from the car's pose at `s`.
fn wheel(w: &WheelSetup, s: &Step) -> Wheel {
    let t = w.spring[2];
    let (wc, body) = chains(w, s);
    let settings = WheelSettings {
        center: v3(w.center[0], w.center[1], w.center[2]),
        radius: w.radius,
        suspension_distance: w.dist,
        target_position: t,
        force_app_point_distance: w.fapp,
    };
    let f = suspension_frame(&wc, &body, v3(s.cmass[0], s.cmass[1], s.cmass[2]), &settings);
    let app = [f.force_app.x, f.force_app.y, f.force_app.z];
    Wheel {
        radius: w.radius,
        width: 0.1,
        mass: w.mass,
        moi: 0.5 * w.mass * w.radius * w.radius,
        damping: w.damp,
        spring: w.spring[0],
        damper: w.spring[1],
        max_compression: f.max_compression,
        max_droop: f.max_droop,
        sprung_mass: 0.0,
        centre: [f.centre.x, f.centre.y, f.centre.z],
        susp_dir: [0.0, -1.0, 0.0],
        susp_app: app,
        tire_app: app,
        layer_mask: u32::MAX,
    }
}

/// Every wheel at `s`, sprung masses from their centres (ResetSprungMasses: centres are already CoM-relative).
fn wheels_at(setup: &[WheelSetup], s: &Step) -> Vec<Wheel> {
    let mut wheels: Vec<Wheel> = setup.iter().map(|w| wheel(w, s)).collect();
    let centres: Vec<[f32; 3]> = wheels.iter().map(|w| w.centre).collect();
    let sprung = sprung_masses(&centres, [0.0; 3], s.mass, 1).expect("sprung masses");
    for (w, m) in wheels.iter_mut().zip(sprung) {
        w.sprung_mass = m;
    }
    wheels
}

fn ulps(a: f32, b: f32) -> u64 {
    let k = |x: f32| { let i = x.to_bits() as i32; if i < 0 { i64::from(i32::MIN) - i64::from(i) } else { i64::from(i) } };
    (k(a) - k(b)).unsigned_abs()
}

/// Largest ulp gap between our mapping at each step's pose and Unity's dumped sim data, per field.
fn compare_inputs(setup: &[WheelSetup], steps: &[Step], unity: &[Wheel], at: usize) {
    let worst = |ours: &[Wheel]| {
        let v = |f: fn(&Wheel) -> [f32; 3]| ours.iter().zip(unity).map(|(o, u)| (0..3).map(|i| ulps(f(o)[i], f(u)[i])).max().unwrap()).max().unwrap();
        let s = |f: fn(&Wheel) -> f32| ours.iter().zip(unity).map(|(o, u)| ulps(f(o), f(u))).max().unwrap();
        [v(|w| w.centre), v(|w| w.susp_app), s(|w| w.sprung_mass), s(|w| w.max_compression), s(|w| w.max_droop)]
    };
    let exact: Vec<usize> = (0..steps.len()).filter(|&k| worst(&wheels_at(setup, &steps[k])).iter().all(|&d| d == 0)).collect();
    let here = worst(&wheels_at(setup, &steps[at]));
    // shapes added/removed after the last ResetSprungMasses can leave the mass an ulp or two from the one it used
    let centres: Vec<[f32; 3]> = wheels_at(setup, &steps[at]).iter().map(|w| w.centre).collect();
    let mb = steps[at].mass.to_bits() as i64;
    let near = (-2i64..=2).find(|d| {
        let out = sprung_masses(&centres, [0.0; 3], f32::from_bits((mb + d) as u32), 1).expect("sprung masses");
        out.iter().zip(unity).all(|(o, u)| o.to_bits() == u.sprung_mass.to_bits())
    });
    eprintln!("inputs ours vs unity (dumped at step {at}) ulp: centre {} app {} sprung {} (exact at mass {near:?} ulp) comp {} droop {}; all exact at steps {exact:?}",
        here[0], here[1], here[2], here[3], here[4]);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opt = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let flag = |k: &str| args.iter().any(|a| a == k);
    let (path, car, actor) = (&args[1], &args[2], &args[3]);
    let limit: usize = opt("--steps").map_or(usize::MAX, |s| s.parse().unwrap());
    let mode: u32 = opt("--mode").map_or(0, |s| s.parse().unwrap());
    let (setup, steps) = parse(path, car, actor);
    eprintln!("{} wheels, {} steps, {} with a vehicle update", setup.len(), steps.len(), steps.iter().filter(|s| s.set.is_some()).count());
    let mut wheels = wheels_at(&setup, &steps[0]);
    if let Some((at, u)) = unity_inputs(path, car, actor) {
        compare_inputs(&setup, &steps, &u, at);
        if flag("--unity-inputs") {
            wheels = u;
        }
    }
    if flag("--inputs-only") {
        return;
    }
    let bounds = |steps: &[Step]| {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for s in steps {
            for a in 0..3 {
                (lo[a], hi[a]) = (lo[a].min(s.gpose[a] - 4.0), hi[a].max(s.gpose[a] + 4.0));
            }
        }
        (lo, hi)
    };
    // the statics around the car and around each SPIKE_WORLD car (they can stand far apart)
    let mut boxes = vec![bounds(&steps)];
    boxes.extend(rig::world_cars().iter().map(|(id, actor)| bounds(&parse(path, id, actor).1)));
    let src = WorldSrc::load(statics::MAP, statics::LIBRARY, statics::STRINGPOOL).expect("world");
    let mut st = Vec::new();
    for (lo, hi) in boxes {
        st.extend(statics::region(&src, lo, hi, u32::MAX, TerrainOpts::default()).expect("statics"));
    }
    eprintln!("{} statics", st.len());
    // --shapes: the car's own colliders and vanilla's scene (layer matrix from --layers, default truth's)
    let with_shapes = flag("--shapes");
    let cfg = if with_shapes {
        dropped::scene_cfg(layers(&opt("--layers").unwrap_or_else(|| "out/truth/26139947/layers.json".into())))
    } else {
        SceneCfg::default()
    };
    // --scene-flags N: PxSceneFlags in place of the config's (solver experiments)
    // --friction N: PxFrictionType (1/2 take PhysX's SolverCoreGeneralPF)
    let cfg = SceneCfg {
        scene_flags: opt("--scene-flags").map_or(cfg.scene_flags, |s| s.parse().unwrap()),
        friction_type: opt("--friction").map_or(cfg.friction_type, |s| s.parse().unwrap()),
        threads: opt("--threads").map_or(cfg.threads, |s| s.parse().unwrap()),
        ..cfg
    };
    let mut world = World::new(&cfg).expect("world");
    for a in &st {
        world.add_static(a.pose, &[a.shape()]).expect("static");
    }
    let (stab, pos_iters, vel_iters) = (
        opt("--stab").map_or(0.01, |s| s.parse().unwrap()),
        opt("--pos-iters").map_or(3, |s| s.parse().unwrap()),
        opt("--vel-iters").map_or(1, |s| s.parse().unwrap()),
    );
    if let Some(i) = args.iter().position(|a| a == "--door") {
        let seed = Seed { b2w: flag("--b2w"), b2a: flag("--b2a"), seed_dyn: flag("--seed-dyn"), full: true, wheels: usize::MAX };
        let flags = opt("--flags").map(|s| s.parse().unwrap());
        rig::run_pair(&mut world, path, (car, actor), (&args[i + 1], &args[i + 2]), &seed, flags, limit, with_shapes, |s| rig::body(s, stab, pos_iters, vel_iters));
        return;
    }
    let s0 = &steps[0];
    let body = Body {
        mass: s0.mass,
        inertia: s0.it,
        com_pose: s0.cmass,
        linear_damping: 0.25,
        angular_damping: 1.5,
        sleep_threshold: 0.005,
        stabilization_threshold: opt("--stab").map_or(0.01, |s| s.parse().unwrap()),
        pos_iters: opt("--pos-iters").map_or(3, |s| s.parse().unwrap()),
        vel_iters: opt("--vel-iters").map_or(1, |s| s.parse().unwrap()),
        body_flags: 0,
        lin_vel: s0.lv,
        ang_vel: s0.av,
        ..Body::kinematic()
    };
    let own = if with_shapes { shapes(path, car, None) } else { Vec::new() };
    eprintln!("{} car shapes", own.len());
    let id = world.add_dynamic(s0.gpose, &own, &body).expect("body");
    let mut veh = world.vehicle(id, &wheels, 0, mode).expect("vehicle");
    // --copies N: N more shapeless bodies driven like the car, so the vehicle constraints batch as in a busy scene
    let ncopies: usize = opt("--copies").map_or(0, |s| s.parse().unwrap());
    assert!(ncopies == 0 || !with_shapes, "--copies needs shapeless bodies");
    let mut copies: Vec<(u32, Vehicle)> = (0..ncopies)
        .map(|_| {
            let c = world.add_dynamic(s0.gpose, &[], &body).expect("copy body");
            (c, world.vehicle(c, &wheels, 0, mode).expect("copy vehicle"))
        })
        .collect();
    let dt = 0.0625;
    let (mut exact, mut n) = (0, 0);
    let (full, verbose, unity_hits) = (flag("--full"), flag("--verbose"), flag("--unity-hits"));
    let (seed_dyn, b2w, b2a) = (flag("--seed-dyn"), flag("--b2w"), flag("--b2a"));
    let seed = Seed { b2w, b2a, seed_dyn, full, wheels: setup.len() };
    for (k, s) in steps.iter().enumerate().take(limit) {
        // --unity-hits: the next dump's GetGroundHit (this update's query) in place of our raycast's point/normal
        let hits: Option<Vec<Option<([f32; 3], [f32; 3])>>> = unity_hits.then(|| {
            steps.get(k + 1).map_or(Vec::new(), |x| x.wheels.iter().map(|w| w.hit.map(|h| ([h[0], h[1], h[2]], [h[3], h[4], h[5]]))).collect())
        });
        for (c, cv) in &mut copies {
            seed.load(&mut world, *c, cv, s);
            world.vehicle_step(cv, dt, [0.0, -9.81, 0.0], hits.as_deref());
        }
        seed.load(&mut world, id, &mut veh, s);
        let (vo, out) = world.vehicle_step(&mut veh, dt, [0.0, -9.81, 0.0], hits.as_deref());
        if full && let Some(next) = steps.get(k + 1) {
            world.step(dt);
            let st = world.state(id);
            let ours = [st.p[0], st.p[1], st.p[2], st.q[0], st.q[1], st.q[2], st.q[3]];
            let dp: u64 = (0..7).map(|a| ulps(ours[a], next.gpose[a])).max().unwrap();
            let dv: u64 = (0..3).map(|a| ulps(st.v[a], next.lv[a]).max(ulps(st.w[a], next.av[a]))).max().unwrap();
            println!("step {k} -> {} pose {dp} vel {dv} ulp  forces {}  y {} / {}", k + 1, s.forces.len(), st.p[1], next.gpose[1]);
            if verbose {
                let pts: usize = world.contacts().iter().map(|p| p.points.len()).sum();
                println!("  v {:?} / {:?}  w {:?} / {:?}  contact points {pts}", st.v, next.lv, st.w, next.av);
                let hex = |w: &[u32]| w.iter().map(|x| format!("{x:08x}")).collect::<Vec<_>>().join(" ");
                let ours = veh.dyn_words();
                println!("  dyn ours  {}\n  dyn unity {}", hex(&ours[..24]), hex(&next.dyn_words[..24.min(next.dyn_words.len())]));
                // past the dyn data: every word that differs (pointers included)
                let diff: Vec<String> = (24..ours.len().min(next.dyn_words.len())).filter(|&i| ours[i] != next.dyn_words[i])
                    .map(|i| format!("{i}:{:08x}/{:08x}", ours[i], next.dyn_words[i])).collect();
                println!("  dyn tail diff {}", diff.join(" "));
                // stock VehicleConstraintData at word 158: suspension-limit, sticky-forward, sticky-side active flags
                println!("  constraint flags {:08x} {:08x} {:08x}", ours[186], ours[215], ours[244]);
            }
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
