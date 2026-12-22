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

pub(super) fn after(uid: u64, veh: &mut Vehicle, out: &VehicleOut, hits: &[WheelOut]) {
    for (i, h) in hits.iter().enumerate() {
        tracing::debug!(target: "physx_trace", "car {uid} w {i} air {} hit {} {} {} jounce {}", h.in_air, hex(&h.point), hex(&h.normal), hex(&[h.spring_force]), hex(&[h.jounce]));
    }
    let words: Vec<f32> = veh.dyn_words()[..48].iter().map(|&w| f32::from_bits(w)).collect();
    tracing::debug!(target: "physx_trace", "car {uid} vdyn {}", hex(&words));
    tracing::debug!(target: "physx_trace", "car {uid} updated lv {} av {}", hex(&out.lin_vel), hex(&out.ang_vel));
}
