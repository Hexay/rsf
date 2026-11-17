//! CoreCLR through hostfxr, resolved at runtime: `<dotnet root>/host/fxr/<newest>/libhostfxr`.
//! The host assembly is loaded into the default AssemblyLoadContext (hdt_load_assembly), so
//! assemblies Oxide loads by path share its types; `APP_PATHS` lets the default binder find
//! the host directory's dependencies.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use libloading::Library;

#[cfg(unix)]
type CharT = u8;
#[cfg(windows)]
type CharT = u16;

#[cfg(unix)]
fn enc(s: &str) -> Vec<CharT> {
    s.bytes().chain(std::iter::once(0)).collect()
}
#[cfg(windows)]
fn enc(s: &str) -> Vec<CharT> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[repr(C)]
struct InitParams {
    size: usize,
    host_path: *const CharT,
    dotnet_root: *const CharT,
}

type InitForConfig = unsafe extern "C" fn(*const CharT, *const InitParams, *mut *mut c_void) -> i32;
type SetProperty = unsafe extern "C" fn(*mut c_void, *const CharT, *const CharT) -> i32;
type GetDelegate = unsafe extern "C" fn(*mut c_void, i32, *mut *mut c_void) -> i32;
type LoadAssembly = unsafe extern "C" fn(*const CharT, *mut c_void, *mut c_void) -> i32;
type GetFunctionPointer = unsafe extern "C" fn(
    *const CharT,
    *const CharT,
    *const CharT,
    *mut c_void,
    *mut c_void,
    *mut *mut c_void,
) -> i32;

const HDT_GET_FUNCTION_POINTER: i32 = 6;
const HDT_LOAD_ASSEMBLY: i32 = 7;
/// `UNMANAGEDCALLERSONLY_METHOD`: the target is `[UnmanagedCallersOnly]`, no delegate type.
const UNMANAGED_CALLERS_ONLY: *const CharT = usize::MAX as *const CharT;

/// The dotnet install: `DOTNET_ROOT`, else the usual locations, else beside `dotnet` on PATH.
pub fn dotnet_root() -> Option<PathBuf> {
    let env = std::env::var_os("DOTNET_ROOT").map(PathBuf::from);
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".dotnet"));
    let on_path = std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join("dotnet"))
            .find(|d| d.is_file())
            .and_then(|d| std::fs::canonicalize(d).ok())
            .and_then(|d| d.parent().map(Path::to_path_buf))
    });
    [env, Some("/usr/lib/dotnet".into()), Some("/usr/share/dotnet".into()), home, on_path]
        .into_iter()
        .flatten()
        .find(|r| r.join("host/fxr").is_dir())
}

fn newest_fxr(root: &Path) -> Option<PathBuf> {
    let lib = if cfg!(windows) { "hostfxr.dll" } else { "libhostfxr.so" };
    let mut vers: Vec<(Vec<u64>, PathBuf)> = std::fs::read_dir(root.join("host/fxr"))
        .ok()?
        .flatten()
        .filter(|e| e.path().join(lib).is_file())
        .map(|e| {
            let v = e.file_name().to_string_lossy().split(['.', '-']).map(|p| p.parse().unwrap_or(0)).collect();
            (v, e.path().join(lib))
        })
        .collect();
    vers.sort();
    vers.pop().map(|(_, p)| p)
}

/// A running CoreCLR; one per process (hostfxr refuses a second runtime). hostfxr stays
/// loaded for the process: CoreCLR cannot be unloaded.
#[derive(Clone, Copy)]
pub struct Runtime {
    get_fn: GetFunctionPointer,
}

impl Runtime {
    /// Starts the runtime from `<host_dir>/<assembly>.runtimeconfig.json` and loads the assembly.
    pub fn start(host_dir: &Path, assembly: &str) -> Result<Runtime, String> {
        let root = dotnet_root().ok_or("no .NET install found (set DOTNET_ROOT)")?;
        let fxr_path = newest_fxr(&root).ok_or_else(|| format!("no hostfxr under {}", root.display()))?;        let dll = host_dir.join(format!("{assembly}.dll"));
        let config = host_dir.join(format!("{assembly}.runtimeconfig.json"));
        for p in [&dll, &config] {
            if !p.is_file() {
                return Err(format!("{} missing (build it: task plugins:build)", p.display()));
            }
        }
        // SAFETY: loading hostfxr runs its (trusted, Microsoft-shipped) initializers.
        let fxr = unsafe { Library::new(&fxr_path) }.map_err(|e| format!("{}: {e}", fxr_path.display()))?;
        let fxr: &'static Library = Box::leak(Box::new(fxr));
        // SAFETY: symbol types follow hostfxr.h for the exported names.
        let (init, set_prop, get_delegate) = unsafe {
            let init = *fxr.get::<InitForConfig>(b"hostfxr_initialize_for_runtime_config\0").map_err(|e| e.to_string())?;
            let set = *fxr.get::<SetProperty>(b"hostfxr_set_runtime_property_value\0").map_err(|e| e.to_string())?;
            let get = *fxr.get::<GetDelegate>(b"hostfxr_get_runtime_delegate\0").map_err(|e| e.to_string())?;
            (init, set, get)
        };
        let cfg = enc(&config.to_string_lossy());
        let root_s = enc(&root.to_string_lossy());
        let params = InitParams { size: size_of::<InitParams>(), host_path: std::ptr::null(), dotnet_root: root_s.as_ptr() };
        let mut handle = std::ptr::null_mut();
        // SAFETY: valid NUL-terminated strings and params outlive the call.
        let rc = unsafe { init(cfg.as_ptr(), &params, &mut handle) };
        if rc < 0 || handle.is_null() {
            return Err(format!("hostfxr_initialize_for_runtime_config {}: {rc:#x}", config.display()));
        }
        let (key, val) = (enc("APP_PATHS"), enc(&host_dir.to_string_lossy()));
        // SAFETY: handle is live; strings are NUL-terminated.
        unsafe { set_prop(handle, key.as_ptr(), val.as_ptr()) };
        let load: LoadAssembly = delegate(get_delegate, handle, HDT_LOAD_ASSEMBLY)?;
        let get_fn: GetFunctionPointer = delegate(get_delegate, handle, HDT_GET_FUNCTION_POINTER)?;
        let dll_s = enc(&dll.to_string_lossy());
        // SAFETY: path is NUL-terminated; null load context = default ALC.
        let rc = unsafe { load(dll_s.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut()) };
        if rc < 0 {
            return Err(format!("load_assembly {}: {rc:#x}", dll.display()));
        }
        Ok(Runtime { get_fn })
    }

    /// The address of a static `[UnmanagedCallersOnly]` method, `type_name` assembly-qualified.
    pub fn function(&self, type_name: &str, method: &str) -> Result<*mut c_void, String> {
        let (t, m) = (enc(type_name), enc(method));
        let mut out = std::ptr::null_mut();
        // SAFETY: NUL-terminated strings; the sentinel delegate type is hostfxr's documented value.
        let rc = unsafe {
            (self.get_fn)(t.as_ptr(), m.as_ptr(), UNMANAGED_CALLERS_ONLY, std::ptr::null_mut(), std::ptr::null_mut(), &mut out)
        };
        if rc < 0 || out.is_null() {
            return Err(format!("get_function_pointer {type_name}::{method}: {rc:#x}"));
        }
        Ok(out)
    }
}

fn delegate<F: Copy>(get: GetDelegate, handle: *mut c_void, kind: i32) -> Result<F, String> {
    let mut out = std::ptr::null_mut();
    // SAFETY: handle is a live host context.
    let rc = unsafe { get(handle, kind, &mut out) };
    if rc < 0 || out.is_null() {
        return Err(format!("hostfxr_get_runtime_delegate({kind}): {rc:#x}"));
    }
    // SAFETY: F is the function pointer type hostfxr documents for `kind`.
    Ok(unsafe { std::mem::transmute_copy::<*mut c_void, F>(&out) })
}
