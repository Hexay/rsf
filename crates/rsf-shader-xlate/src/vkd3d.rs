//! vkd3d-shader's `vkd3d_shader_compile` (DXBC-TPF -> SPIR-V binary) through a DLL found at run
//! time; where it is looked for and why it is never linked: README § vkd3d.

use libloading::Library;
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::path::{Path, PathBuf};

#[cfg(windows)]
const FILE: &str = "libvkd3d-shader-1.dll";
#[cfg(not(windows))]
const FILE: &str = "libvkd3d-shader.so.1";

/// Directory or file override.
pub const ENV: &str = "RSF_VKD3D";

const STRUCTURE_TYPE_COMPILE_INFO: c_uint = 0;
const SOURCE_DXBC_TPF: c_uint = 1;
const TARGET_SPIRV_BINARY: c_uint = 1;
const LOG_ERROR: c_uint = 1;
const OPTION_API_VERSION: c_uint = 4;
/// `VKD3D_SHADER_API_VERSION_1_19`: the behaviour set the fix-ups were written against.
const API_VERSION: c_uint = 19;

#[repr(C)]
struct Code {
    code: *const c_void,
    size: usize,
}

#[repr(C)]
struct CompileOption {
    name: c_uint,
    value: c_uint,
}

#[repr(C)]
struct CompileInfo {
    ty: c_uint,
    next: *const c_void,
    source: Code,
    source_type: c_uint,
    target_type: c_uint,
    options: *const CompileOption,
    option_count: c_uint,
    log_level: c_uint,
    source_name: *const c_char,
}

type CompileFn = unsafe extern "C" fn(*const CompileInfo, *mut Code, *mut *mut c_char) -> c_int;
type FreeCodeFn = unsafe extern "C" fn(*mut Code);
type FreeMessagesFn = unsafe extern "C" fn(*mut c_char);
type VersionFn = unsafe extern "C" fn(*mut c_uint, *mut c_uint) -> *const c_char;

pub struct Vkd3d {
    compile: CompileFn,
    free_code: FreeCodeFn,
    free_messages: FreeMessagesFn,
    pub version: (u32, u32),
    pub path: PathBuf,
    _lib: Library,
}

/// Where the DLL is looked for, in order; a bare file name means the system loader's search.
pub fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os(ENV).map(PathBuf::from) {
        out.push(if p.is_dir() { p.join(FILE) } else { p });
    }
    if let Some(d) = crate::cache::user_dir() {
        out.push(d.join("vkd3d").join(FILE));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        out.push(d.join(FILE));
    }
    out.push(PathBuf::from(FILE));
    out
}

fn open(path: &Path) -> Result<Library, libloading::Error> {
    // Gotcha: the DLL's own imports (libgcc_s_seh-1.dll) sit beside it, not on PATH.
    #[cfg(windows)]
    {
        const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x8;
        let flags = if path.is_absolute() { LOAD_WITH_ALTERED_SEARCH_PATH } else { 0 };
        // SAFETY: loads a library the user installed for this purpose; its initialisers are vkd3d's.
        unsafe { libloading::os::windows::Library::load_with_flags(path, flags).map(Into::into) }
    }
    #[cfg(not(windows))]
    // SAFETY: as above.
    unsafe {
        Library::new(path)
    }
}

impl Vkd3d {
    pub fn load() -> Result<Self, String> {
        let tried = candidates();
        let mut errors = Vec::new();
        for path in &tried {
            if path.is_absolute() && !path.is_file() {
                errors.push(format!("{}: not found", path.display()));
                continue;
            }
            match open(path).map_err(|e| e.to_string()).and_then(|lib| Self::bind(lib, path)) {
                Ok(v) => return Ok(v),
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
        Err(format!(
            "vkd3d-shader not found; install it as described in crates/rsf-shader-xlate/README.md \
             (or set {ENV}). Tried:\n  {}",
            errors.join("\n  ")
        ))
    }

    fn bind(lib: Library, path: &Path) -> Result<Self, String> {
        // SAFETY: the symbols are vkd3d-shader's public C API with the signatures of its 1.x header.
        unsafe {
            let sym = |e: libloading::Error| e.to_string();
            let compile = *lib.get::<CompileFn>(b"vkd3d_shader_compile\0").map_err(sym)?;
            let free_code = *lib.get::<FreeCodeFn>(b"vkd3d_shader_free_shader_code\0").map_err(sym)?;
            let free_messages =
                *lib.get::<FreeMessagesFn>(b"vkd3d_shader_free_messages\0").map_err(sym)?;
            let version = *lib.get::<VersionFn>(b"vkd3d_shader_get_version\0").map_err(sym)?;
            let (mut major, mut minor) = (0, 0);
            version(&mut major, &mut minor);
            if (major, minor) < (1, API_VERSION) {
                return Err(format!("vkd3d-shader {major}.{minor} is older than 1.{API_VERSION}"));
            }
            Ok(Self {
                compile,
                free_code,
                free_messages,
                version: (major, minor),
                path: path.to_path_buf(),
                _lib: lib,
            })
        }
    }

    /// One DXBC container (SM4/5) to SPIR-V words.
    pub fn compile(&self, dxbc: &[u8]) -> Result<Vec<u32>, String> {
        let options = [CompileOption {
            name: OPTION_API_VERSION,
            value: API_VERSION,
        }];
        let info = CompileInfo {
            ty: STRUCTURE_TYPE_COMPILE_INFO,
            next: std::ptr::null(),
            source: Code {
                code: dxbc.as_ptr().cast(),
                size: dxbc.len(),
            },
            source_type: SOURCE_DXBC_TPF,
            target_type: TARGET_SPIRV_BINARY,
            options: options.as_ptr(),
            option_count: options.len() as c_uint,
            log_level: LOG_ERROR,
            source_name: std::ptr::null(),
        };
        let mut out = Code {
            code: std::ptr::null(),
            size: 0,
        };
        let mut messages: *mut c_char = std::ptr::null_mut();
        // SAFETY: `info` and what it points at outlive the call; `out`/`messages` are vkd3d's to
        // fill and are freed with its own functions below.
        unsafe {
            let rc = (self.compile)(&info, &mut out, &mut messages);
            let text = if messages.is_null() {
                String::new()
            } else {
                let t = CStr::from_ptr(messages).to_string_lossy().trim().to_string();
                (self.free_messages)(messages);
                t
            };
            if rc < 0 || out.code.is_null() {
                return Err(format!("vkd3d_shader_compile: error {rc}: {text}"));
            }
            let bytes = std::slice::from_raw_parts(out.code.cast::<u8>(), out.size);
            let words = crate::spirv::words(bytes);
            (self.free_code)(&mut out);
            Ok(words)
        }
    }
}
