//! A vehicle's `VehicleFixedUpdate` records in a probe.jsonl, for `physx_one_step`.

use std::path::Path;

use rsf_vehicle::{Kind, Vehicle};
use serde_json::Value;

const SLIDING: i32 = 0x4000_0000;

pub struct Rec {
    pub time: f32,
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    pub spin: [f32; 3],
    pub asleep: bool,
    pub flags: i32,
    /// A snowmobile's `linearDamping` and `angularDamping`.
    pub damping: Option<[f32; 2]>,
    pub realtime: f32,
    pub frame: i64,
    /// The recorded entity's, not the probed function's.
    class: String,
    pub v: Value,
}

pub fn float(x: &Value) -> f32 {
    match x.as_str() {
        Some(s) => f32::from_bits(u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()),
        None => x.as_f64().unwrap() as f32,
    }
}

pub fn floats<const N: usize>(x: &Value) -> [f32; N] {
    std::array::from_fn(|i| float(&x[i]))
}

pub fn load(path: &Path, uid: u64) -> Vec<Rec> {
    let text = std::fs::read_to_string(path).unwrap();
    let mine = format!("\"ent\":{uid},");
    let step = |l: &&str| l.contains(".VehicleFixedUpdate\"") || l.contains("\"HotAirBalloon.FixedUpdate\"");
    let rows = text.lines().filter(step).filter(|l| l.contains(&mine)).map(|l| {
        let r: Value = serde_json::from_str(l).unwrap();
        let v = r["v"].clone();
        let b = v.get("this.rigidBody").unwrap_or(&v["this.myRigidbody"]);
        Rec {
            time: float(&r["pre"]["fxt"]),
            position: floats(&b["position"]),
            rotation: floats(&b["rotation"]),
            velocity: floats(&b["linearVelocity"]),
            spin: floats(&b["angularVelocity"]),
            asleep: b["sleeping"] == true,
            flags: v["this.flags"].as_i64().unwrap() as i32,
            damping: v.get("this.rigidBody.linearDamping").map(|l| [float(l), float(&v["this.rigidBody.angularDamping"])]),
            realtime: float(&r["pre"]["rrt"]),
            frame: r["pre"]["clk"][2].as_i64().unwrap(),
            class: r["pre"]["nodes"][0]["type"].as_str().unwrap().to_owned(),
            v,
        }
    });
    let out: Vec<Rec> = rows.collect();
    assert!(out.len() > 1, "no records of {uid}");
    out
}

impl Rec {
    pub fn is(&self, class: &str) -> bool {
        self.class == class
    }

    pub fn f(&self, name: &str) -> f32 {
        float(self.raw(name))
    }

    pub fn raw(&self, name: &str) -> &Value {
        &self.v[format!("this.{name}")]
    }

    pub fn list(&self, name: &str) -> Vec<f32> {
        self.raw(name).as_array().unwrap().iter().map(float).collect()
    }

    /// A sidecar's own Rigidbody: pose (place, rotation), velocity and spin.
    pub fn sidecar(&self) -> Option<([f32; 7], [f32; 3], [f32; 3])> {
        let b = self.v.get("this.sidecarRigidBody").filter(|b| b.is_object())?;
        let (p, q) = (floats::<3>(&b["position"]), floats::<4>(&b["rotation"]));
        Some(([p[0], p[1], p[2], q[0], q[1], q[2], q[3]], floats(&b["linearVelocity"]), floats(&b["angularVelocity"])))
    }

    pub fn is_boat(&self) -> bool {
        ["MotorRowboat", "RHIB", "Tugboat", "Kayak"].iter().any(|c| self.is(c)) || self.is_sub() || self.is_dpv()
    }

    pub fn is_dpv(&self) -> bool {
        self.is("DiverPropulsionVehicle")
    }

    pub fn is_sub(&self) -> bool {
        self.is("BaseSubmarine") || self.is("SubmarineDuo")
    }

    pub fn is_balloon(&self) -> bool {
        self.is("HotAirBalloon")
    }

    pub fn on(&self, name: &str) -> bool {
        *self.raw(name) == true
    }

    pub fn burnout(&self) -> bool {
        self.on("inBurnoutMode")
    }

    pub fn wheel(&self, name: &str, i: usize) -> &Value {
        &self.v[format!("this.carPhysics.wheelData.*.{name}")][i]
    }

    pub fn prefab(&self) -> &'static str {
        match self.class.as_str() {
            "MotorRowboat" => "assets/content/vehicles/boats/rowboat/rowboat.prefab",
            "RHIB" => "assets/content/vehicles/boats/rhib/rhib.prefab",
            "Tugboat" => "assets/content/vehicles/boats/tugboat/tugboat.prefab",
            "Kayak" => "assets/content/vehicles/boats/kayak/kayak.prefab",
            "BaseSubmarine" => "assets/content/vehicles/submarine/submarinesolo.entity.prefab",
            "SubmarineDuo" => "assets/content/vehicles/submarine/submarineduo.entity.prefab",
            "DiverPropulsionVehicle" => "assets/content/vehicles/dpv/dpv.deployed.prefab",
            "HotAirBalloon" =>"assets/prefabs/deployable/hot air balloon/hotairballoon.prefab",
            "RidableHorse" => "assets/content/vehicles/horse/ridablehorse.prefab",
            "ModularCar" => "assets/content/vehicles/modularcar/admin_prefabs/2_modules/car_2mod_01.prefab",
            // entities.json: only the human-powered ones have the hop
            "Bike" if self.sidecar().is_some() => "assets/content/vehicles/bikes/motorbike_sidecar.prefab",
            "Bike" if self.f("rigidBody.mass") < 200.0 => "assets/content/vehicles/bikes/pedalbike.prefab",
            "Bike" => "assets/content/vehicles/bikes/motorbike.prefab",
            "Snowmobile" => "assets/content/vehicles/snowmobiles/snowmobile.prefab",
            other => panic!("no reader for {other}"),
        }
    }

    /// What the steps are grouped by.
    pub fn kind(&self) -> String {
        if self.is_boat() {
            return super::physx_one_step_boat::kind(self);
        }
        if self.is_balloon() {
            return super::physx_one_step_balloon::kind(self);
        }
        if self.is("Bike") || self.is("ModularCar") {
            return super::physx_one_step_wheels::kind(self);
        }
        if self.is("RidableHorse") {
            let on = |n: &str| self.v[format!("this.{n}")] == true;
            let air = if on("isGrounded") { "" } else { " air" };
            let (slide, skid) = (if self.flags & SLIDING != 0 { " slide" } else { "" }, if on("isSkidding") { " skid" } else { "" });
            return format!("gait{} gas{:+}{air}{slide}{skid}", self.v["this.currentGait"], self.f("throttleInput"));
        }
        let wheels = (0..6).filter(|&i| *self.wheel("isGrounded", i) == true).count();
        let turn = if self.f("SteerInput") == 0.0 { "" } else { " turn" };
        format!("gas{:+} brake{} wheels{wheels}{turn}", self.f("ThrottleInput"), self.f("BrakeInput"))
    }

    /// The fields the step reads, into our model; the clocked ground check runs in the steps it ran in there.
    pub fn model(&self, v: &mut Vehicle, next: &Rec) {
        if v.kind == Kind::Horse {
            let h = &mut v.horse;
            h.gait = self.v["this.currentGait"].as_u64().unwrap() as u8;
            (h.throttle, h.steer) = (self.f("throttleInput"), self.f("steerInput"));
            // a leader has no keys down
            let led = self.flags & crate::base::flags::RESERVED16 != 0;
            (h.forward_down, h.backward_down) = (!led && h.throttle > 0.0, !led && h.throttle < 0.0);
            (h.stamina, h.max_stamina) = (self.f("currentStamina"), self.f("currentMaxStamina"));
            h.grounded = self.v["this.isGrounded"] == true;
            (h.normal_variation, h.avoid_steer) = (self.f("normalVariation"), self.f("avoidanceSteeringInput") as i32);
            h.avoiding = self.f("currentAvoidanceState") != 0.0;
            h.next_ground_check = if self.f("nextGroundNormalCheckTime") == next.f("nextGroundNormalCheckTime") { f32::MAX } else { -1.0 };
            h.run.averaged_up = floats(&self.v["this.averagedUp"]);
            h.run.target_up = floats(&self.v["this.targetUp"]);
            (h.run.ground_angle, h.run.air_time) = (self.f("groundAngle"), self.f("airTime"));
            h.run.skidding = self.v["this.isSkidding"] == true;
            let (factor, after) = (self.f("currentWaterFactor"), next.f("currentWaterFactor"));
            h.run.water.factor = factor;
            h.run.water.over |= after != 0.0;
            // while it swims every step checks; else a new factor tells that this one did
            h.run.water.checked = if factor != after || self.flags & rsf_vehicle::flags::RESERVED13 != 0 { f32::MIN } else { f32::MAX };
            return;
        }
        if self.is("Bike") || self.is("ModularCar") {
            return super::physx_one_step_wheels::model(self, v);
        }
        (v.ride.throttle, v.ride.brake, v.ride.steer) = (self.f("ThrottleInput"), self.f("BrakeInput"), self.f("SteerInput"));
        let Some(st) = &mut v.car.physics else { return };
        (st.steer_angle, st.drive_wheel_velocity) = (self.f("carPhysics.SteerAngle"), self.f("carPhysics.DriveWheelVelocity"));
        for (i, w) in st.wheels.iter_mut().enumerate() {
            w.is_grounded = *self.wheel("isGrounded", i) == true;
            (w.downforce, w.angular_velocity) = (float(self.wheel("downforce", i)), float(self.wheel("angularVelocity", i)));
            (w.tyre_force, w.tyre_slip) = (floats(self.wheel("tyreForce", i)), floats(self.wheel("tyreSlip", i)));
            w.local_velocity = floats(self.wheel("localVelocity", i));
        }
    }

    /// Our model after the step against this record: the largest difference (a horse's in `averagedUp` and the ground angle,
    /// a snowmobile's in a tyre's force) and the fields, ours/theirs.
    pub fn own_state(&self, v: &Vehicle) -> (f32, String) {
        if v.kind == Kind::Horse {
            let (h, up) = (&v.horse, floats::<3>(&self.v["this.averagedUp"]));
            let off = (0..3).map(|i| (h.run.averaged_up[i] - up[i]).abs()).fold(0.0, f32::max);
            let note = format!(
                "gas {:.3}/{:.3} turn {}/{} angle {:.3}/{:.3} grounded {}/{} gait {}/{} skid {}/{} up {:?}/{up:?}",
                h.throttle, self.f("throttleInput"), h.steer, self.f("steerInput"), h.run.ground_angle, self.f("groundAngle"), h.grounded, self.v["this.isGrounded"], h.gait, self.v["this.currentGait"], h.run.skidding, self.v["this.isSkidding"], h.run.averaged_up
            );
            return (off.max((h.run.ground_angle - self.f("groundAngle")).abs()), note);
        }
        if self.is("Bike") || self.is("ModularCar") {
            return super::physx_one_step_wheels::own_state(self, v);
        }
        let Some(st) = &v.car.physics else { return (0.0, String::new()) };
        let mut off = 0.0f32;
        let mut note = format!(
            "flags {:x}/{:x} throttle {}/{} drag {:.4}/{:.4} {:?} steer {:.4}/{:.4} drive {:.4}/{:.4}",
            v.flags, self.flags, v.ride.throttle, self.f("ThrottleInput"), v.terrain.prev_mod_drag, self.f("rigidBody.linearDamping"), v.terrain.material, st.steer_angle, self.f("carPhysics.SteerAngle"), st.drive_wheel_velocity, self.f("carPhysics.DriveWheelVelocity")
        );
        for (i, w) in st.wheels.iter().enumerate() {
            let (force, slip) = (floats::<2>(self.wheel("tyreForce", i)), floats::<2>(self.wheel("tyreSlip", i)));
            off = off.max((w.tyre_force[0] - force[0]).abs()).max((w.tyre_force[1] - force[1]).abs());
            note += &format!(
                " | {i} {}/{} down {:.1}/{:.1} force {:.1},{:.1}/{:.1},{:.1} slip {:.4},{:.4}/{:.4},{:.4} spin {:.3}/{:.3} v {:.4?}/{:.4?}",
                w.is_grounded, self.wheel("isGrounded", i), w.downforce, float(self.wheel("downforce", i)), w.tyre_force[0], w.tyre_force[1], force[0], force[1],
                w.tyre_slip[0], w.tyre_slip[1], slip[0], slip[1], w.angular_velocity, float(self.wheel("angularVelocity", i)), w.local_velocity, floats::<2>(self.wheel("localVelocity", i))
            );
        }
        (off, note)
    }
}
