//! Touch-found pairs of two dynamic bodies (`cpp/touches.cpp`): what Unity turns into
//! `OnCollisionEnter` on both.

use std::ffi::c_void;

use super::World;

unsafe extern "C" {
    fn rsfpx_touches(w: *mut c_void, out: *mut u32, cap: u32) -> u32;
}

impl World {
    /// The body pairs (actor 0, actor 1) that began touching in the steps since the last call,
    /// in PhysX's report order.
    pub fn touches(&mut self) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        let mut buf = [0u32; 512];
        loop {
            let n = unsafe { rsfpx_touches(self.0, buf.as_mut_ptr(), (buf.len() / 2) as u32) } as usize;
            out.extend(buf[..2 * n].chunks_exact(2).map(|p| (p[0], p[1])));
            if n < buf.len() / 2 {
                return out;
            }
        }
    }
}
