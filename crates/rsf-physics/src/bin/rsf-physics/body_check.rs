//! `body-check --oracle <physx_oracle> [--n N] [--seed S]`: random PxRigidDynamic states through `rigid::body::Body`
//! (eFORCE addForce + addTorque, getGlobalPose, getMass, inertiaTensor, GetAccumulatedForce/Torque) and through
//! vanilla's own functions on a fake actor (tools/unity-native, `ac` lines), then setGlobalPose (`sg` lines); counts
//! answers whose bits differ.

use rsf_physics::{Quat, quat};

use super::box_check::{Rng, hex, unit};
use super::flag;
use super::oracle_lines::compare;

fn rotation(r: &mut Rng) -> Quat {
    if r.next() < 0.2 {
        return Quat::IDENTITY;
    }
    let a = unit(r.vec(-1.0, 1.0));
    let (s, c) = (r.range(-1.0, 1.0), r.range(-1.0, 1.0));
    let n = (s * s + c * c).sqrt().max(1e-3);
    quat(a.x * s / n, a.y * s / n, a.z * s / n, c / n)
}

/// A car-sized body (inverse mass/inertia of 1e-4…1, a tenth zero), posed ±500 m with a ±1 m centre of mass,
/// carrying earlier accumulators half the time, pushed by forces up to 1e5 and torques up to 1e4.
fn case(r: &mut Rng) -> String {
    let inv =|r: &mut Rng| if r.next() < 0.1 { 0.0 } else { 10f32.powf(r.range(-4.0, 0.0)) };
    let w = [inv(r), inv(r), inv(r), inv(r)];
    let cq = rotation(r);
    let cp = r.vec(-1.0, 1.0);
    let bq = rotation(r);
    let bp = r.vec(-500.0, 500.0);
    let mut accs = [0.0f32; 12];
    if r.next() < 0.5 {
        accs.iter_mut().for_each(|a| *a = r.range(-50.0, 50.0));
    }
    let (f, t) = (r.vec(-1e5, 1e5), r.vec(-1e4, 1e4));
    let step = if r.next() < 0.5 { 0.03125 } else { r.range(0.001, 0.1) };
    let mut all = w.to_vec();
    all.extend([cq.x, cq.y, cq.z, cq.w, cp.x, cp.y, cp.z, bq.x, bq.y, bq.z, bq.w, bp.x, bp.y, bp.z]);
    all.extend(accs);
    all.extend([f.x, f.y, f.z, t.x, t.y, t.z, step]);
    format!("ac {}\n", hex(&all))
}

/// setGlobalPose: a ±1 m mass frame and a ±500 m pose whose quaternion is off unit by up to 1e-3 half the time.
fn pose_case(r: &mut Rng) -> String {
    let (cq, cp, p) = (rotation(r), r.vec(-1.0, 1.0), r.vec(-500.0, 500.0));
    let k = if r.next() < 0.5 { 1.0 + r.range(-1e-3, 1e-3) } else { 1.0 };
    let q = rotation(r);
    format!("sg {}\n", hex(&[cq.x, cq.y, cq.z, cq.w, cp.x, cp.y, cp.z, q.x * k, q.y * k, q.z * k, q.w * k, p.x, p.y, p.z]))
}

pub fn run(argv: &[String]) -> Result<(), String> {
    let n: usize = flag(argv, "--n").and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let mut rng = Rng(flag(argv, "--seed").and_then(|s| s.parse().ok()).unwrap_or(0x2545_f491_4f6c_dd1d));
    let lines: Vec<String> = (0..n).map(|_| case(&mut rng)).collect();
    compare(argv, "body-check", &lines, 23, rsf_physics::rigid::body::oracle_ac_line)?;
    let poses: Vec<String> = (0..n).map(|_| pose_case(&mut rng)).collect();
    compare(argv, "body-check setGlobalPose", &poses, 14, rsf_physics::rigid::body::oracle_sg_line)?;
    let frames: Vec<String> = (0..n).map(|_| cmass_case(&mut rng)).collect();
    compare(argv, "body-check setCMassLocalPose", &frames, 14, rsf_physics::rigid::body::oracle_sc_line).map(|_| ())
}

/// setCMassLocalPose: a body (unit mass frame and body2World) given a new mass frame whose q is off unit by up
/// to 1e-3 half the time.
fn cmass_case(r: &mut Rng) -> String {
    let (cq, cp, bq, bp) = (rotation(r), r.vec(-1.0, 1.0), rotation(r), r.vec(-500.0, 500.0));
    let k = if r.next() < 0.5 { 1.0 + r.range(-1e-3, 1e-3) } else { 1.0 };
    let (nq, np) = (rotation(r), r.vec(-1.0, 1.0));
    let w = [cq.x, cq.y, cq.z, cq.w, cp.x, cp.y, cp.z, bq.x, bq.y, bq.z, bq.w, bp.x, bp.y, bp.z];
    format!("sc {} {}\n", hex(&w), hex(&[nq.x * k, nq.y * k, nq.z * k, nq.w * k, np.x, np.y, np.z]))
}
