//! A body's PxsBodyCore poses (body2World, body2Actor) and its shapes' transform-cache entries
//! (`cpp/core_probe.cpp`), printed per step as `core` lines in the format tools/truth/src/PxIds.cs
//! writes for vanilla (`RSF_PX_CORE=1`; docs/archive/physx/physx-stage12.md).

use std::ffi::c_void;

use crate::World;

unsafe extern "C" {
    fn rsfpx_body_core(w: *mut c_void, id: u32, out: *mut f32, cap: u32) -> u32;
    fn rsfpx_core_layout(w: *mut c_void, id: u32, out: *mut i64) -> u32;
    fn rsfpx_body_sleep(w: *mut c_void, id: u32, out: *mut u32) -> u32;
    fn rsfpx_body_bounds(w: *mut c_void, id: u32, out: *mut f32) -> u32;
}

impl World {
    /// body2World, body2Actor, then each shape's cache transform: 7 floats each (q, then p).
    pub fn body_core(&self, id: u32) -> Vec<f32> {
        let mut buf = [0f32; 7 * 10];
        let n = unsafe { rsfpx_body_core(self.0, id, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        buf[..n].to_vec()
    }

    /// wakeCounter, solverWakeCounter, numCountedInteractions, numBodyInteractions.
    pub fn body_sleep(&self, id: u32) -> (f32, f32, u32, u32) {
        let mut o = [0u32; 4];
        unsafe { rsfpx_body_sleep(self.0, id, o.as_mut_ptr()) };
        (f32::from_bits(o[0]), f32::from_bits(o[1]), o[2], o[3])
    }
}

pub fn on() -> bool {
    std::env::var_os("RSF_PX_CORE").is_some()
}

/// `core <tag> <i> b2w … b2a … tc …` per body in `ids` (i = its index), f32 bits in hex.
pub fn print(world: &World, tag: &str, ids: &[Option<u32>]) {
    for (i, id) in ids.iter().enumerate() {
        let Some(id) = *id else { continue };
        let v = world.body_core(id);
        let (wc, swc, nc, nb) = world.body_sleep(id);
        let mut bd = [0f32; 7];
        unsafe { rsfpx_body_bounds(world.0, id, bd.as_mut_ptr()) };
        let mut line = format!("core {tag} {i} sl {} wc {wc} {swc} ni {nc} {nb} cd {:?}", world.state(id).sleeping, bd);
        for (j, c) in v.chunks(7).enumerate() {
            line.push_str([" b2w", " b2a", " tc"][j.min(2)]);
            for f in c {
                line.push_str(&format!(" {:08x}", f.to_bits()));
            }
        }
        println!("{line}");
    }
}

/// Offsets for PxIds.cs (order: `rsfpx_core_layout`), from a throwaway kinematic box.
pub fn layout() -> Vec<i64> {
    let mut w = World::new(&crate::SceneCfg::default()).expect("scene");
    let shape = [crate::Shape::new(crate::Shape::BOX, 0.5, 0.5, 0.5)];
    let d = w.add_dynamic([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0], &shape, &crate::Body::kinematic()).expect("dynamic");
    let mut out = [0i64; 12];
    let n = unsafe { rsfpx_core_layout(w.0, d, out.as_mut_ptr()) } as usize;
    out[..n].to_vec()
}
