//! CarShapesTap history lines (RSF_TAP_CAR_PX_VEL=1) for one car: its fixed steps, WheelCollider setup and
//! Unity's live PxVehicle sim data.

use rsf_physx::Shape;
use rsf_physx::joints::D6;
use rsf_physx::vehicle::Wheel;

#[derive(Default, Clone)]
pub struct UWheel {
    pub sm: f32,
    /// motorTorque, brakeTorque, steerAngle (degrees) as CarPhysics left them for this simulate.
    pub torque: [f32; 3],
    pub hit: Option<[f32; 7]>,
}

#[derive(Default, Clone)]
pub struct Step {
    pub frame: u32,
    /// The Rigidbody slept at the dump (no vehicle update this step).
    pub sleep: bool,
    /// The car root's Transform (p xyz, q xyzw), which lags the actor until the physics sync.
    pub tf: [f32; 7],
    pub gpose: [f32; 7],
    pub cmass: [f32; 7],
    pub mass: f32,
    pub it: [f32; 3],
    pub lv: [f32; 3],
    pub av: [f32; 3],
    /// Rigidbody drag, angularDrag.
    pub damp: [f32; 2],
    pub wheels: Vec<UWheel>,
    pub set: Option<([f32; 3], [f32; 3])>,
    /// CarPhysics' AddForceAtPosition calls in this VehicleFixedUpdate: (force, torque), eFORCE.
    pub forces: Vec<([f32; 3], [f32; 3])>,
    /// Unity's PxVehicleWheels4DynData before this step's update (`vdyn`).
    pub dyn_words: Vec<u32>,
    /// body2World and body2Actor (q xyzw, p xyz) when Unity's vehicle update wrote the velocities (CarPxHook).
    pub b2w_at_update: Option<([f32; 7], [f32; 7])>,
}

pub struct WheelSetup {
    pub local: [f32; 3],
    pub rot: [f32; 4],
    pub radius: f32,
    pub mass: f32,
    pub dist: f32,
    pub spring: [f32; 3],
    pub center: [f32; 3],
    pub fapp: f32,
    pub damp: f32,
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

fn px(t: &[&str], steps: &mut [Step], pending: &mut Vec<([f32; 3], [f32; 3])>) {
    match t[1] {
        "addForce" => pending.push((after::<3>(t, "arg"), [0.0; 3])),
        "addTorque" => pending.last_mut().expect("torque after force").1 = after::<3>(t, "arg"),
        "setLinearVelocity" | "setAngularVelocity" => {
            let v = after::<3>(t, "arg");
            let Some(s) = steps.last_mut() else { return };
            if t.contains(&"b2w") {
                s.b2w_at_update = Some((after::<7>(t, "b2w"), after::<7>(t, "cm")));
            }
            let set = s.set.get_or_insert(([0.0; 3], [0.0; 3]));
            if t[1] == "setLinearVelocity" { set.0 = v } else { set.1 = v }
        }
        _ => {}
    }
}

pub fn parse(path: &str, car: &str, actor: &str) -> (Vec<WheelSetup>, Vec<Step>) {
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
                    frame: t[3].parse().expect("frame"),
                    sleep: t.iter().position(|x| *x == "sleep").is_some_and(|i| t[i + 1] == "1"),
                    tf: after::<7>(&t, "tf"),
                    gpose: pq(after::<7>(&t, "gpose")),
                    cmass: pq(after::<7>(&t, "cmass")),
                    mass: after::<1>(&t, "mass")[0],
                    it: after::<3>(&t, "it"),
                    lv: after::<3>(&t, "lv"),
                    av: after::<3>(&t, "av"),
                    damp: after::<2>(&t, "damp"),
                    forces: std::mem::take(&mut pending),
                    ..Step::default()
                });
                cur = Some(steps.len() - 1);
            } else if t[0] == "fixed" || t[0] == "init" {
                cur = None;
            }
            if t[0] == "px" && t.get(2) == Some(&actor) {
                px(&t, &mut steps, &mut pending);
            }
            continue;
        }
        if t[0] == "wp" && in_init {
            let l = after::<7>(&t, "local");
            setup.push(WheelSetup {
                local: [l[0], l[1], l[2]],
                rot: [l[3], l[4], l[5], l[6]],
                radius: after::<1>(&t, "radius")[0],
                mass: after::<1>(&t, "mass")[0],
                dist: after::<1>(&t, "dist")[0],
                spring: after::<3>(&t, "spring"),
                center: after::<3>(&t, "center"),
                fapp: after::<1>(&t, "fapp")[0],
                damp: after::<1>(&t, "wdamp")[0],
            });
        } else if t[0] == "vdyn" && t.len() > 26 && let Some(i) = cur {
            steps[i].dyn_words = t[2..].iter().map(|x| u32::from_str_radix(x, 16).unwrap_or(0)).collect();
        } else if t[0] == "w" && let Some(i) = cur {
            let hit = t.iter().position(|x| *x == "hit").map(|_| after::<7>(&t, "hit"));
            steps[i].wheels.push(UWheel { sm: after::<1>(&t, "sm")[0], torque: after::<3>(&t, "torque"), hit });
        }
    }
    (setup, steps)
}

/// The car's solid, enabled box/sphere/capsule shapes at its first fixed step, in the actor frame as PhysX holds them
/// (`s` lines: pose q xyzw p xyz, geom PxGeometryType + params). Materials aren't dumped: Unity's default.
/// `upto`: the last list printed at or before that frame instead (a car whose modules were added after its init).
pub fn shapes(path: &str, car: &str, upto: Option<u32>) -> Vec<Shape<'static>> {
    let text = std::fs::read_to_string(path).expect("history");
    let (mut cur, mut fresh) = (false, false);
    let mut out = Vec::new();
    for line in text.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if !line.starts_with(' ') {
            if cur && upto.is_none() {
                break;
            }
            // a list prints only when it changes: an unchanged body's first full list is its init's
            cur = matches!(t.first(), Some(&"fixed") | Some(&"init")) && t.get(1) == Some(&car);
            if cur && let Some(f) = upto && t.get(3).and_then(|x| x.parse::<u32>().ok()).is_some_and(|x| x > f) {
                break;
            }
            fresh = true;
            continue;
        }
        if cur && t[0] == "s" && std::mem::take(&mut fresh) {
            out.clear();
        }
        let field = |k: &str| t.iter().position(|x| *x == k).map(|i| t[i + 1]);
        if !cur || t[0] != "s" || field("trig") != Some("0") || field("en") != Some("1") {
            continue;
        }
        let g = after::<4>(&t, "geom");
        let kind = match g[0].to_bits() {
            0 => Shape::SPHERE,
            2 => Shape::CAPSULE,
            3 => Shape::BOX,
            other => {
                eprintln!("{car}: skipped a shape of geometry type {other}");
                continue;
            }
        };
        let mut s = Shape::new(kind, g[1], g[2], g[3]);
        s.pose = pq(after::<7>(&t, "pose"));
        s.layer = field("layer").and_then(|l| l.parse().ok()).expect("layer");
        out.push(s);
    }
    out
}

/// The first live D6 joint (RamJointTap `joint d6` line: its D6JointData; the `jcon` line after it: its NpConstraint,
/// flags at word 14, break force and torque at 31/32) and the fixed step of `car` it was dumped in, with the raw
/// NpConstraint words.
pub fn d6_joint(path: &str, car: &str) -> Option<(usize, D6, Vec<u32>)> {
    let text = std::fs::read_to_string(path).ok()?;
    let words = |t: &[&str]| t.iter().map(|x| u32::from_str_radix(x, 16).unwrap_or(0)).collect::<Vec<u32>>();
    let (mut step, mut data, mut obj, mut local) = (0usize, None, None, None);
    for line in text.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.first() == Some(&"fixed") && t.get(1) == Some(&car) {
            step += 1;
        } else if t.first() == Some(&"joint") && t.get(1) == Some(&"d6") && step > 0 && data.is_none() {
            (data, obj) = (Some(words(&t[3..])), Some(t[2].to_owned()));
        } else if t.first() == Some(&"jobj") && data.is_some() && obj.as_deref() == t.get(1).copied() {
            // mLocalPose[2] at +0x28
            let w = words(&t[2..]);
            local = Some([0, 7].map(|o| std::array::from_fn(|i| f32::from_bits(w[10 + o + i]))));
        } else if t.first() == Some(&"jcon") && data.is_some() && obj.as_deref() == t.get(1).copied() {
            let con = words(&t[2..]);
            let f = |i: usize| f32::from_bits(con[i]);
            let d6 = D6 { local: local?, data: data?, flags: con[14] as u16, break_force: f(31), break_torque: f(32) };
            return Some((step - 1, d6, con));
        }
    }
    None
}

/// Unity's layer collision matrix (truth `layers.json`).
pub fn layers(path: &str) -> [u32; 32] {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let v: serde_json::Value = serde_json::from_str(&text).expect("layers json");
    let rows: Vec<u32> = v["collides"].as_array().expect("collides").iter().map(|r| r.as_u64().expect("row") as u32).collect();
    rows.try_into().expect("32 rows")
}

/// Unity's live PxVehicleWheels4SimData (the first block of 4 wheels) from CarWheelTap's actor scan (`vsim`, or the
/// older `vmem s<i>` dump whose word 64 is `mActor`, sim data 28 words later), and the fixed step it was dumped in.
pub fn unity_inputs(path: &str, car: &str, actor: &str) -> Option<(usize, Vec<Wheel>)> {
    let text = std::fs::read_to_string(path).ok()?;
    let a = u64::from_str_radix(actor, 16).ok()?;
    let (mut cur, mut step) = (false, 0usize);
    for line in text.lines() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if !line.starts_with(' ') {
            cur = t.first() == Some(&"fixed") && t.get(1) == Some(&car);
            step += usize::from(cur);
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
        return Some((step - 1, (0..4).map(|k| Wheel {
            spring: f(12 * k), damper: f(12 * k + 1), max_compression: f(12 * k + 2), max_droop: f(12 * k + 3), sprung_mass: f(12 * k + 4),
            radius: f(48 + 12 * k), width: f(48 + 12 * k + 1), mass: f(48 + 12 * k + 2), moi: f(48 + 12 * k + 3), damping: f(48 + 12 * k + 4),
            susp_dir: v(160 + 3 * k), susp_app: v(172 + 3 * k), tire_app: v(184 + 3 * k), centre: v(196 + 3 * k),
            layer_mask: u32::MAX,
        }).collect()));
    }
    None
}
