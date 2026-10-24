//! RenderDoc's in-application API. With `ORACLE_RDOC=1` and the oracle started under RenderDoc
//! (`renderdoccmd capture`), each reference draw is bracketed as one frame capture: a D3D11
//! capture of a real Rust shader with known inputs, which validates `fidelity rdc export` and
//! `shader-oracle replay` (docs/client/FIDELITY.md § Captured draws). No-op otherwise.

use std::ffi::c_void;
use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows::core::{Interface, s};

type GetApi = unsafe extern "C" fn(version: i32, out: *mut *mut c_void) -> i32;
type Bracket = unsafe extern "C" fn(device: *mut c_void, window: *mut c_void) -> u32;

/// eRENDERDOC_API_Version_1_1_2.
const API_VERSION: i32 = 10102;
/// Slots of StartFrameCapture / EndFrameCapture in RENDERDOC_API_1_1_2 (renderdoc_app.h).
const START: usize = 19;
const END: usize = 21;

pub struct Capture {
    end: Bracket,
    device: *mut c_void,
}

/// Starts a frame capture on `device` when asked to and RenderDoc is loaded in this process.
pub fn begin(device: &impl Interface) -> Option<Capture> {
    std::env::var_os("ORACLE_RDOC")?;
    // SAFETY: renderdoc.dll is only present when RenderDoc injected it; RENDERDOC_GetAPI fills a
    // table of function pointers whose layout renderdoc_app.h fixes per API version.
    unsafe {
        let module = GetModuleHandleA(s!("renderdoc.dll")).ok()?;
        let get: GetApi = std::mem::transmute(GetProcAddress(module, s!("RENDERDOC_GetAPI"))?);
        let mut table: *mut c_void = std::ptr::null_mut();
        if get(API_VERSION, &mut table) != 1 || table.is_null() {
            return None;
        }
        let slots = table as *const *const c_void;
        let start: Bracket = std::mem::transmute(*slots.add(START));
        let end: Bracket = std::mem::transmute(*slots.add(END));
        let device = device.as_raw();
        start(device, std::ptr::null_mut());
        Some(Capture { end, device })
    }
}

impl Capture {
    pub fn end(self) {
        // SAFETY: same table and device as `begin`.
        let ok = unsafe { (self.end)(self.device, std::ptr::null_mut()) };
        eprintln!(
            "shader-oracle: RenderDoc frame capture {}",
            if ok == 1 { "written" } else { "failed" }
        );
    }
}
