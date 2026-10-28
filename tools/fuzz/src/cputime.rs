//! This thread's CPU time: the slow-step oracle measures work, not wall time, which other
//! processes on a busy machine inflate tenfold. Wall time off Windows.

use std::time::Duration;

#[cfg(windows)]
mod imp {
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn GetThreadTimes(t: isize, create: *mut FileTime, exit: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    }

    /// Kernel + user time in 100 ns units.
    pub fn now() -> Option<u64> {
        let (mut c, mut e, mut k, mut u) = Default::default();
        // SAFETY: the pseudo-handle is always valid for the calling thread, and the four
        // pointers are to live locals of the declared layout.
        let ok = unsafe { GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u) };
        let t = |f: &FileTime| (u64::from(f.high) << 32) | u64::from(f.low);
        (ok != 0).then(|| t(&k) + t(&u))
    }
}

pub struct Stopwatch {
    wall: std::time::Instant,
    #[cfg(windows)]
    cpu: Option<u64>,
}

impl Stopwatch {
    pub fn start() -> Self {
        Self {
            wall: std::time::Instant::now(),
            #[cfg(windows)]
            cpu: imp::now(),
        }
    }

    pub fn elapsed(&self) -> Duration {
        #[cfg(windows)]
        if let (Some(a), Some(b)) = (self.cpu, imp::now()) {
            return Duration::from_nanos(b.saturating_sub(a) * 100);
        }
        self.wall.elapsed()
    }
}
