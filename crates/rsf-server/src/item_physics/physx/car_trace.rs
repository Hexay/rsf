//! Diagnostic, target `physx_trace`: a car's vehicle setup and each vehicle update as f32 bits, in the words the tap's
//! `vsim`, `w` and `px setLinearVelocity` lines hold for vanilla (tools/tap/src/CarWheelTap.cs, CarPxHook.cs).

use rsf_physx::World;
use rsf_physx::vehicle::{Vehicle, VehicleOut, Wheel, WheelOut};

pub(super) fn on() -> bool {
    tracing::enabled!(target: "physx_trace", tracing::Level::DEBUG)
}

fn hex(words: &[f32]) -> String {
    words.iter().map(|x| format!("{:08x}", x.to_bits())).collect::<Vec<_>>().join(" ")
}

/// The actor's shapes in order: owner entity, then the shape words (`rsf_physics::rigid::attach::shape_words`).
pub(super) fn shapes(uid: u64, body: &rsf_physics::rigid::body::Body) {
    for (i, (s, o)) in body.shapes.iter().zip(&body.owners).enumerate() {
        let words = s.iter().map(|w| format!("{w:08x}")).collect::<Vec<_>>().join(" ");
        tracing::debug!(target: "physx_trace", "car {uid} shape {i} owner {} words {words}", o.first().copied().unwrap_or_default());
    }
}

pub(super) fn setup(uid: u64, wheels: &[Wheel]) {
    for (i, w) in wheels.iter().enumerate() {
        let susp = hex(&[w.max_compression, w.max_droop, w.sprung_mass]);
        tracing::debug!(target: "physx_trace", "car {uid} wheel {i} susp {susp} centre {} app {}", hex(&w.centre), hex(&w.susp_app));
    }
}

/// The core before the update (body2World q p, body2Actor q p, mass frame, velocities).
pub(super) fn before(uid: u64, px: &World, id: u32) {
    let (core, st) = (px.body_core(id), px.state(id));
    let core = core.get(..14).unwrap_or_default();
    tracing::debug!(target: "physx_trace", "car {uid} update b2w {} cm {} lv {} av {}", hex(&core[..7.min(core.len())]), hex(core.get(7..).unwrap_or_default()), hex(&st.v), hex(&st.w));
}

/// Global pose q p, as the tap's `gpose`.
pub(super) fn force(uid: u64, px: &World, id: u32, force: &[f32], torque: &[f32]) {
    let st = px.state(id);
    tracing::debug!(target: "physx_trace", "car {uid} force {} torque {} gpose {} {}", hex(force), hex(torque), hex(&st.q), hex(&st.p));
}

/// Each grounded wheel as its forces left it: hit directions, downforce, velocities, rig and tyre force.
pub(crate) fn tyres(uid: u64, speed: f32, st: &rsf_vehicle::car_physics::State) {
    if !on() {
        return;
    }
    for (i, w) in st.wheels.iter().enumerate().filter(|(_, w)| w.is_grounded) {
        let (dirs, vel) = (hex(&[w.hit.forward_dir, w.hit.sideways_dir].concat()), hex(&w.velocity));
        let rest = hex(&[w.local_velocity, w.local_rig_force, w.tyre_force].concat());
        tracing::debug!(target: "physx_trace", "car {uid} tyre {i} steer {:?} angle {:?} speed {} dirs {dirs} vel {vel} down {} grip {} rest {rest}", st.steer_angle, st.speed_angle, hex(&[speed]), hex(&[w.downforce]), hex(&[w.handbrake_grip_current]));
    }
}

pub(super) fn after(uid: u64, veh: &mut Vehicle, out: &VehicleOut, hits: &[WheelOut]) {
    for (i, h) in hits.iter().enumerate() {
        tracing::debug!(target: "physx_trace", "car {uid} w {i} air {} hit {} {} {} jounce {}", h.in_air, hex(&h.point), hex(&h.normal), hex(&[h.spring_force]), hex(&[h.jounce]));
    }
    let words: Vec<f32> = veh.dyn_words()[..48].iter().map(|&w| f32::from_bits(w)).collect();
    tracing::debug!(target: "physx_trace", "car {uid} vdyn {}", hex(&words));
    tracing::debug!(target: "physx_trace", "car {uid} updated lv {} av {}", hex(&out.lin_vel), hex(&out.ang_vel));
}
