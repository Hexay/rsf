//! `drop-spike <answers> [--case NAME] [--trace]`: replays every DropOracle case
//! (research/physx-spike.md) in PhysX 4.1.2 under a few scene-config variants and compares each step's pose and
//! velocities against vanilla's, bit for bit.

use rsf_physx::oracle::{self, Case, hex};
use rsf_physx::{Body, SceneCfg, Shape, State, World, body_flag, scene_flag};

struct Variant {
    name: &'static str,
    flags: u32,
    wake: Option<f32>,
}

const BASE: u32 = scene_flag::ENABLE_PCM | scene_flag::ENABLE_CCD;
const VARIANTS: &[Variant] = &[
    Variant { name: "pcm+ccd", flags: BASE, wake: None },
    Variant { name: "sat+ccd", flags: scene_flag::ENABLE_CCD, wake: None },
    Variant { name: "pcm", flags: scene_flag::ENABLE_PCM, wake: None },
    Variant { name: "pcm+ccd+fei", flags: BASE | scene_flag::ENABLE_FRICTION_EVERY_ITERATION, wake: None },
    Variant { name: "pcm+ccd+stab", flags: BASE | scene_flag::ENABLE_STABILIZATION, wake: None },
    Variant { name: "pcm+ccd+det", flags: BASE | scene_flag::ENABLE_ENHANCED_DETERMINISM, wake: None },
    Variant { name: "pcm+ccd wake20dt", flags: BASE, wake: Some(20.0 * 0.0625) },
];

fn rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = q;
    let u = [x, y, z];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let t = cross(u, v).map(|c| c * 2.0);
    let ut = cross(u, t);
    [0, 1, 2].map(|i| v[i] + w * t[i] + ut[i])
}

fn qmul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] + a[1] * b[3] + a[2] * b[0] - a[0] * b[2],
        a[3] * b[2] + a[2] * b[3] + a[0] * b[1] - a[1] * b[0],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn material(s: &mut Shape, m: Option<[f32; 5]>) {
    let [sf, df, rest, fc, rc] = m.unwrap_or([0.6, 0.6, 0.0, 0.0, 0.0]);
    (s.static_friction, s.dynamic_friction, s.restitution) = (sf, df, rest);
    (s.friction_combine, s.restitution_combine) = (fc as u32, rc as u32);
}

fn shapes(case: &Case) -> Result<Vec<Shape>, String> {
    let mut out = Vec::new();
    for c in case.colliders.iter().filter(|c| c.enabled && !c.trigger) {
        let p: Vec<f32> = c.params.iter().take(6).filter_map(|w| hex(w).ok()).collect();
        let ls = c.lossy.map(f32::abs);
        let center = [p[0] * c.lossy[0], p[1] * c.lossy[1], p[2] * c.lossy[2]];
        let mut local_q = c.rel_q;
        let mut s = match c.kind.as_str() {
            "BoxCollider" => Shape::new(Shape::BOX, p[3] * ls[0] * 0.5, p[4] * ls[1] * 0.5, p[5] * ls[2] * 0.5),
            "SphereCollider" => Shape::new(Shape::SPHERE, p[3] * ls[0].max(ls[1]).max(ls[2]), 0.0, 0.0),
            "CapsuleCollider" => {
                let dir: usize = c.params[5].parse().map_err(|e| format!("{e}"))?;
                let (r, h) = (hex(&c.params[3])?, hex(&c.params[4])?);
                let others = [0, 1, 2].into_iter().filter(|&i| i != dir).map(|i| ls[i]).fold(0.0f32, f32::max);
                let radius = r * others;
                let half = (h * ls[dir] * 0.5 - radius).max(0.0);
                let h2 = std::f32::consts::FRAC_1_SQRT_2;
                let turn = match dir {
                    1 => [0.0, 0.0, h2, h2],
                    2 => [0.0, -h2, 0.0, h2],
                    _ => [0.0, 0.0, 0.0, 1.0],
                };
                local_q = qmul(local_q, turn);
                Shape::new(Shape::CAPSULE, radius, half, 0.0)
            }
            other => return Err(format!("{other} not supported by the spike ({:?})", &c.params[..3.min(c.params.len())])),
        };
        let off = rotate(c.rel_q, center);
        s.pose = [c.rel_p[0] + off[0], c.rel_p[1] + off[1], c.rel_p[2] + off[2], local_q[0], local_q[1], local_q[2], local_q[3]];
        s.contact_offset = c.contact_offset;
        material(&mut s, c.material);
        out.push(s);
    }
    Ok(out)
}

fn run(case: &Case, v: &Variant, bounce: f32, dt: f32) -> Result<Vec<State>, String> {
    let cfg = SceneCfg {
        bounce_threshold: bounce,
        scene_flags: v.flags,
        wake_counter_reset: v.wake.unwrap_or(0.4),
        broadphase: 1,
        ..SceneCfg::default()
    };
    let mut world = World::new(&cfg).ok_or("scene creation failed")?;
    let g = &case.ground;
    let mut ground = Shape::new(Shape::BOX, g.half[0], g.half[1], g.half[2]);
    ground.contact_offset = g.contact_offset;
    material(&mut ground, g.material);
    world.add_static([g.p[0], g.p[1], g.p[2], g.q[0], g.q[1], g.q[2], g.q[3]], &[ground])?;

    let b = &case.body;
    let s0 = case.states[0];
    let ccd = match b.ccd.as_str() {
        "ContinuousSpeculative" => body_flag::ENABLE_SPECULATIVE_CCD,
        // RSF_CCD_DYNAMIC (body flag bits) overrides the guess, for trying mappings.
        "Continuous" | "ContinuousDynamic" => std::env::var("RSF_CCD_DYNAMIC")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(body_flag::ENABLE_CCD),
        _ => 0,
    };
    let r = b.inertia_rot;
    let body = Body {
        mass: b.mass,
        inertia: b.inertia,
        com_pose: [b.com[0], b.com[1], b.com[2], r[0], r[1], r[2], r[3]],
        linear_damping: b.linear_damping,
        angular_damping: b.angular_damping,
        sleep_threshold: b.sleep_threshold,
        stabilization_threshold: 0.01 * 10.0 * 10.0,
        max_angular_velocity: b.max_angular_velocity,
        max_depenetration_velocity: b.max_depenetration_velocity,
        pos_iters: b.pos_iters,
        vel_iters: b.vel_iters,
        body_flags: ccd,
        lin_vel: [s0[7], s0[8], s0[9]],
        ang_vel: [s0[10], s0[11], s0[12]],
        wake_counter: -1.0,
    };
    let id = world.add_dynamic([s0[0], s0[1], s0[2], s0[3], s0[4], s0[5], s0[6]], &shapes(case)?, &body)?;
    let mut out = vec![world.state(id)];
    for _ in 1..case.states.len() {
        world.step(dt);
        out.push(world.state(id));
    }
    Ok(out)
}

fn flat(s: &State) -> [f32; 13] {
    [s.p[0], s.p[1], s.p[2], s.q[0], s.q[1], s.q[2], s.q[3], s.v[0], s.v[1], s.v[2], s.w[0], s.w[1], s.w[2]]
}

fn ulps(a: f32, b: f32) -> u64 {
    let k = |x: f32| {
        let i = x.to_bits() as i32;
        if i < 0 { i64::from(i32::MIN) - i64::from(i) } else { i64::from(i) }
    };
    (k(a) - k(b)).unsigned_abs()
}

fn report(case: &Case, v: &Variant, ours: &[State], trace: bool) {
    let n = case.states.len();
    let mut first = None;
    let mut max_err = 0.0f32;
    for k in 0..n {
        let (a, b) = (case.states[k], flat(&ours[k]));
        let err = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        max_err = max_err.max(err);
        if first.is_none() && (0..13).any(|i| a[i].to_bits() != b[i].to_bits()) {
            let worst = (0..13).map(|i| ulps(a[i], b[i])).max().unwrap();
            first = Some((k, worst));
        }
        if trace && k < 40 {
            println!("  {k:3} van p {:?} v {:?} sl {}", &a[0..3], &a[7..10], case.sleeping[k]);
            println!("      our p {:?} v {:?} sl {}", &b[0..3], &b[7..10], ours[k].sleeping);
        }
    }
    let vs = case.sleeping.iter().position(|&s| s);
    let os = ours.iter().position(|s| s.sleeping == 1);
    let (a, b) = (case.states[n - 1], flat(&ours[n - 1]));
    let end = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    let rot = (0..4).map(|i| a[3 + i] * b[3 + i]).sum::<f32>().abs().min(1.0).acos().to_degrees() * 2.0;
    let first = first.map_or("none (bit-exact)".into(), |(k, u)| format!("step {k} (max {u} ulp)"));
    println!(
        "{:14} {:16} first diff {:24} end {:.3e} m {:6.2}°  max {:.3e} m  sleep van {:?} ours {:?}",
        case.name, v.name, first, end, rot, max_err, vs, os
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().expect("usage: drop-spike <answers> [--case NAME] [--trace]");
    let only = args.iter().position(|a| a == "--case").map(|i| args[i + 1].clone());
    let trace = args.iter().any(|a| a == "--trace");
    let text = std::fs::read_to_string(path).expect("read answers");
    let answers = oracle::parse(&text).expect("parse answers");
    let setting = |k: &str| answers.settings.get(k).cloned().unwrap_or_default();
    let float = |k: &str| hex(setting(k).split('(').next().unwrap_or("")).unwrap_or(f32::NAN);
    let (bounce, dt) = (float("Physics.bounceThreshold"), float("Time.fixedDeltaTime"));
    println!("bounceThreshold {bounce} fixedDeltaTime {dt} gravity {}", setting("Physics.gravity"));
    for case in answers.cases.iter().filter(|c| only.as_ref().is_none_or(|o| *o == c.name)) {
        let b = &case.body;
        println!(
            "== {} {} on {} ({}): mass {} I {:?} com {:?} damp {}/{} sleep {} iters {}/{} {} colliders {}",
            case.name, case.body_spec, case.ground_spec, case.prefab, b.mass, b.inertia, b.com,
            b.linear_damping, b.angular_damping, b.sleep_threshold, b.pos_iters, b.vel_iters, b.ccd,
            case.colliders.iter().map(|c| format!("{}{}", c.kind, if c.enabled && !c.trigger { "" } else { "(off)" })).collect::<Vec<_>>().join(",")
        );
        for v in VARIANTS {
            match run(case, v, bounce, dt) {
                Ok(ours) => report(case, v, &ours, trace && v.name == VARIANTS[0].name),
                Err(e) => {
                    println!("{:14} skipped: {e}", case.name);
                    break;
                }
            }
        }
    }
}
