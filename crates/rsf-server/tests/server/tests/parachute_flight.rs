//! `Parachute.VehicleFixedUpdate` on a body that writes its calls down, and over rsf-physics' free body.

use rsf_physics::library::ColliderLibrary;
use rsf_physics::{Quat, Vec3, v3};
use serde_json::{Value, json};

use crate::vehicle::parachute_flight::{FlightBody, Inputs, Tuning, remap_val_clamped, vehicle_fixed_update};

const DT: f32 = 0.0625;

/// entities.json's values.
fn tuning() -> Tuning {
    let v = json!({"DamageTester": 1.0, "ConstantForwardForce": 35.0, "ForwardForceMode": "VelocityChange", "TurnForceMode": "Acceleration",
        "BackInputForceMultiplier": 0.6, "ForwardTiltAcceleration": 50.0, "TurnForce": 5.0, "UprightLerpForce": 25.0,
        "TargetDrag": 5.0, "TargetAngularDrag": 1.5,
        "DragCurve": [[0.0, 0.0, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]], "DragDamageCurve": [[0.0, 0.2, 0.0, 0.0], [1.0, 1.0, 0.0, 0.0]],
        "MassDamageCurve": [[0.0, 100.0, 0.0, 0.0], [1.0, 1.0, -29.0, -29.0]],
        "DamageHorizontalVelocityCurve": [[0.0, 5.0, 0.0, 15.0], [1.0, 20.0, 15.0, 0.0]]});
    let Value::Object(m) = v else { unreachable!() };
    Tuning::of(&m).unwrap()
}

#[derive(Default)]
struct Log {
    q: Option<Quat>,
    v: Vec3,
    mass: f32,
    damping: (f32, f32),
    push: Vec3,
    twist: Vec3,
}

impl FlightBody for Log {
    fn rotation(&self) -> Quat {
        self.q.unwrap_or(Quat::IDENTITY)
    }
    fn set_rotation(&mut self, q: Quat) {
        self.q = Some(q);
    }
    fn linear_velocity(&self) -> Vec3 {
        self.v
    }
    fn set_linear_velocity(&mut self, v: Vec3) {
        self.v = v;
    }
    fn set_mass(&mut self, mass: f32) {
        self.mass = mass;
    }
    fn set_damping(&mut self, linear: f32, angular: f32) {
        self.damping = (linear, angular);
    }
    fn add_velocity_change(&mut self, v: Vec3) {
        self.push = v;
    }
    fn add_torque_acceleration(&mut self, t: Vec3) {
        self.twist = t;
    }
}

fn fly(input: [f32; 2], mount_time: f32, health_fraction: f32) -> Log {
    let mut b = Log { v: v3(-30.0, -9.0, 30.0), ..Log::default() };
    let i = Inputs { mount_time, health_fraction, lerped_input: input, transform: Quat::IDENTITY, fixed_delta: DT };
    vehicle_fixed_update(&mut b, &tuning(), &i);
    b
}

#[test]
fn an_open_undamaged_chute_glides_forward_at_full_drag() {
    let b = fly([0.0, 0.0], 5.0, 1.0);
    assert_eq!((b.mass, b.damping), (1.0, (5.0, 1.5)));
    assert_eq!(b.push, v3(0.0, 0.0, 35.0 * DT));
    assert_eq!(b.twist, Vec3::ZERO);
    assert_eq!(b.v, v3(-20.0, -9.0, 20.0), "clamped sideways only");
}

#[test]
fn a_chute_just_opened_has_no_drag_and_no_push() {
    let b = fly([0.0, 0.0], 0.0, 1.0);
    assert_eq!((b.damping, b.push), ((0.0, 0.0), Vec3::ZERO));
}

#[test]
fn leaning_forward_pushes_harder_and_back_brakes() {
    let level = fly([0.0, 0.0], 5.0, 1.0).push.z;
    assert_eq!(fly([0.0, 1.0], 5.0, 1.0).push.z, 85.0 * DT);
    let back = fly([0.0, -1.0], 5.0, 1.0);
    assert!(back.push.z < level * 0.41 && back.push.z > level * 0.39, "{}", back.push.z);
    assert_eq!(fly([0.0, -0.05], 5.0, 1.0).push.z, level, "no brake in the dead zone");
}

#[test]
fn a_side_key_turns_that_way() {
    let (right, left) = (fly([1.0, 0.0], 5.0, 1.0), fly([-1.0, 0.0], 5.0, 1.0));
    assert_eq!((right.twist.y, left.twist.y), (1.0, -1.0));
}

/// `fixedDeltaTime * UprightLerpForce` is over 1: the last lerp undoes the step's bank and pitch.
#[test]
fn every_step_ends_upright() {
    for input in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
        let q = fly(input, 5.0, 1.0).q.unwrap();
        assert!(q.x.abs() < 1e-6 && q.z.abs() < 1e-6, "{input:?}: {q:?}");
    }
}

#[test]
fn a_damaged_chute_falls_faster_and_pushes_less() {
    let b = fly([0.0, 0.0], 5.0, 0.5);
    assert_eq!(b.push.z, 35.0 * DT * 0.5);
    assert!(b.mass > 1.0 && b.damping.0 < 5.0 && b.v.z < 20.0);
}

#[test]
fn the_landing_impulse_maps_to_5_to_50_damage() {
    let hurt = |f| remap_val_clamped(f, 50.0, 400.0, 5.0, 50.0);
    assert_eq!([hurt(50.0), hurt(225.0), hurt(400.0), hurt(1000.0)], [5.0, 27.5, 50.0, 50.0]);
}

#[test]
fn a_prefab_without_colliders_has_no_free_body() {
    let none = crate::vehicle::parachute_body::FreeBody::new(&ColliderLibrary::default(), 1, 1.0, Vec3::ZERO, Quat::IDENTITY);
    assert!(none.is_none());
}

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
/// Vanilla's chute 30968 of out/botfarm/accept-everyday-v1/r1: `<wall> <Time.fixedTime> <x y z ex ey ez as f32 bits>`.
const POSES: &str = "wrong-actions/parachute-1/chute.bits";
/// `Time.time` of the frame that mounted it (the other positions that frame sent).
const MOUNTED: f32 = 153.277_59;

fn bits(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}

/// The recorded glide by ours alone, no recorded track: its rider's `estimatedVelocity` isn't in the capture, so
/// `RSF_CHUTE_V` gives it ("x,y,z"). Prints each step's difference; `physx` names the body.
fn glide(physx: bool) {
    use crate::entity::Transform;
    use crate::vehicle::parachute::Parachute;
    let v: Vec<f32> = std::env::var("RSF_CHUTE_V").unwrap().split(',').map(|x| x.parse().unwrap()).collect();
    let mut sim = super::player_water::boot_with(|c| {
        c.map = std::path::Path::new(OUT).join("m2-26139947-2000/proceduralmap.2000.2026.289.map");
        c.physx = physx;
    });
    let step = std::time::Duration::from_micros(62_500);
    sim.step(step, Vec::new());
    let w = sim.world_mut();
    let prefab = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/misc/parachute/parachute.prefab").unwrap();
    // its spawn message's pose: the rider looked down
    let facing = crate::math::Vec3::new(bits("420cde88"), bits("42b40000"), 0.0);
    let e = crate::entity::spawn::create_entity(w, prefab, crate::math::Vec3::new(-243.0, 80.0, 444.0), facing).unwrap();
    crate::vehicle::parachute_step::set_linear_velocity(w, e, v3(v[0], v[1], v[2]));
    let text = std::fs::read_to_string(std::path::Path::new(OUT).join(POSES)).unwrap();
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split(' ').collect()).collect();
    let first: f32 = rows[0][1].parse().unwrap();
    // the next frame's fixed step reads the recorded mountTime
    w.get_mut::<Parachute>(e).unwrap().mount_stamp = 2.0 * DT - (first - MOUNTED);
    for (row, frame) in (0..rows.len()).zip(2u32..) {
        // a frame that only runs a heartbeat (`Sim::only_a_run`) leaves its fixed step to the next
        for late in [0, 1] {
            sim.step(step * frame + std::time::Duration::from_millis(late), Vec::new());
        }
        let t = *sim.world().get::<Transform>(e).unwrap();
        let want: Vec<f32> = rows[row][2..].iter().map(|b| bits(b)).collect();
        let ours = [t.position.x, t.position.y, t.position.z, t.rotation.x, t.rotation.y, t.rotation.z];
        let d: Vec<f32> = ours.iter().zip(&want).map(|(a, b)| a - b).collect();
        println!("tick {row} {} {}", rows[row][1], d.iter().map(|x| format!("{x:e}")).collect::<Vec<_>>().join(" "));
        assert!(d[..3].iter().all(|x| x.abs() < 0.05), "the glide is another one");
    }
}

#[test]
#[ignore = "needs out/m2-26139947-2000, truth, physics, the recorded poses and RSF_CHUTE_V"]
fn the_recorded_glide_on_the_free_body() {
    glide(false);
}

#[cfg(feature = "physx")]
#[test]
#[ignore = "needs out/m2-26139947-2000, truth, physics, the recorded poses and RSF_CHUTE_V"]
fn the_recorded_glide_on_the_physx_body() {
    glide(true);
}
