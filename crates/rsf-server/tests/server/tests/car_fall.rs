//! Free-flight oracle (research/vehicles/car-sim.md § d3): each car's run of VehicleFixedUpdate dumps in a CarShapesTap
//! history (`lv`/`av`/`damp`/`fdt`, data/scenarios/car-fall.txt) stepped with `Body::integrate` from the first dump's
//! body2World (the px hook's latest `b2w` that gives its gpose), velocities and actor pose against the next dump's,
//! until the first miss (contact). Report only: `RSF_CAR_HIST=<carshapes.txt> cargo test --profile sim -p rsf-server
//! --test server car_fall_oracle -- --ignored --nocapture`.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use rsf_physics::rigid::body::Body;
use rsf_physics::rigid::closest::Pose;
use rsf_physics::rigid::integrate::Step;
use rsf_physics::{quat, v3};

fn f(w: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(w, 16).unwrap())
}

fn words(t: &[&str], key: &str, n: usize) -> Option<Vec<f32>> {
    let i = t.iter().position(|w| *w == key)?;
    Some(t.get(i + 1..i + 1 + n)?.iter().map(|w| f(w)).collect())
}

fn pose(w: &[f32]) -> Pose {
    Pose { q: quat(w[0], w[1], w[2], w[3]), p: v3(w[4], w[5], w[6]) }
}

fn bits(p: &Pose) -> [u32; 7] {
    [p.q.x, p.q.y, p.q.z, p.q.w, p.p.x, p.p.y, p.p.z].map(f32::to_bits)
}

#[derive(Default)]
struct Run {
    body: Option<Body>,
    exact: u32,
    miss: Option<String>,
}

#[test]
#[ignore]
fn car_fall_oracle() {
    let hist = std::fs::read_to_string(std::env::var("RSF_CAR_HIST").unwrap()).unwrap();
    let mut b2ws: Vec<Pose> = Vec::new();
    let mut cars: BTreeMap<String, Run> = BTreeMap::new();
    for line in hist.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.first() == Some(&"px") {
            b2ws.extend(words(&t, "b2w", 7).map(|w| pose(&w)));
            continue;
        }
        if t.first() != Some(&"fixed") {
            continue;
        }
        let (Some(g), Some(cm), Some(lv), Some(av), Some(damp), Some(dt)) =
            (words(&t, "gpose", 7), words(&t, "cmass", 7), words(&t, "lv", 3), words(&t, "av", 3), words(&t, "damp", 2), words(&t, "fdt", 1))
        else {
            continue;
        };
        let frame = t.iter().position(|w| *w == "frame").map_or("?", |i| t[i + 1]);
        let (gpose, cmass) = (pose(&g), pose(&cm));
        let (lv, av) = (v3(lv[0], lv[1], lv[2]), v3(av[0], av[1], av[2]));
        let run = cars.entry(t[1].to_owned()).or_default();
        if run.miss.is_some() {
            continue;
        }
        let Some(prev) = &run.body else {
            let mut b = Body { cmass, lin_vel: lv, ang_vel: av, ..Body::default() };
            let gives = |w: &Pose| Body { body2world: *w, ..b.clone() }.global_pose();
            match b2ws.iter().rev().take(64).find(|w| bits(&gives(w)) == bits(&gpose)) {
                Some(w) => b.body2world = *w,
                None => b.set_global_pose(gpose),
            }
            run.body = Some(b);
            continue;
        };
        let mut b = prev.clone();
        b.integrate(&Step { gravity: v3(0.0, -9.81, 0.0), dt: dt[0], lin_damping: damp[0], ang_damping: damp[1], max_ang_vel_sq: 49.0 });
        let vbits = |a: rsf_physics::Vec3, b: rsf_physics::Vec3| [a.x, a.y, a.z, b.x, b.y, b.z].map(f32::to_bits);
        let vel_ok = vbits(b.lin_vel, b.ang_vel) == vbits(lv, av);
        let pose_ok = bits(&b.global_pose()) == bits(&gpose);
        if vel_ok && pose_ok {
            run.exact += 1;
            run.body = Some(b);
        } else {
            run.miss = Some(format!("frame {frame}: velocity {vel_ok} pose {pose_ok} (ours y {:08x} v.y {:08x}, rec {:08x} {:08x})", b.global_pose().p.y.to_bits(), b.lin_vel.y.to_bits(), gpose.p.y.to_bits(), lv.y.to_bits()));
        }
    }
    for (car, run) in &cars {
        println!("car {car}: {} steps exact, then {}", run.exact, run.miss.as_deref().unwrap_or("end"));
    }
}
