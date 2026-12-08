//! Unity's own Mono (`libmonobdwgc-2.0.so` from a Rust install), dlopened and embedded in this
//! process. Assemblies are read from the install at runtime; nothing is copied.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;

pub type P = *mut c_void;

unsafe extern "C" {
    fn dlopen(file: *const c_char, mode: c_int) -> P;
    fn dlsym(handle: P, name: *const c_char) -> P;
    fn dlerror() -> *const c_char;
}

const RTLD_NOW: c_int = 2;
const RTLD_GLOBAL: c_int = 0x100;
/// `MonoTypeEnum::MONO_TYPE_VOID`.
const TYPE_VOID: c_int = 1;

macro_rules! api {
    ($($name:ident: fn($($a:ty),*) $(-> $r:ty)?;)*) => {
        struct Api { $($name: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl Api {
            fn load(h: P) -> Result<Api, String> {
                Ok(Api { $($name: {
                    // SAFETY: h is a live dlopen handle and the name is NUL-terminated.
                    let s = unsafe { dlsym(h, concat!(stringify!($name), "\0").as_ptr().cast()) };
                    if s.is_null() { return Err(format!("libmono lacks {}", stringify!($name))); }
                    // SAFETY: the symbol has this C signature (mono/jit/jit.h, mono/metadata/*.h).
                    unsafe { std::mem::transmute::<P, unsafe extern "C" fn($($a),*) $(-> $r)?>(s) }
                },)* })
            }
        }
    };
}

api! {
    mono_jit_parse_options: fn(c_int, *mut *mut c_char);
    mono_set_dirs: fn(*const c_char, *const c_char);
    mono_set_assemblies_path: fn(*const c_char);
    mono_jit_init_version: fn(*const c_char, *const c_char) -> P;
    mono_domain_assembly_open: fn(P, *const c_char) -> P;
    mono_assembly_get_image: fn(P) -> P;
    mono_class_from_name: fn(P, *const c_char, *const c_char) -> P;
    mono_method_desc_new: fn(*const c_char, c_int) -> P;
    mono_method_desc_search_in_class: fn(P, P) -> P;
    mono_method_desc_free: fn(P);
    mono_method_signature: fn(P) -> P;
    mono_signature_get_return_type: fn(P) -> P;
    mono_signature_get_params: fn(P, *mut P) -> P;
    mono_type_get_type: fn(P) -> c_int;
    mono_type_is_byref: fn(P) -> c_int;
    mono_class_from_mono_type: fn(P) -> P;
    mono_class_value_size: fn(P, *mut u32) -> c_int;
    mono_runtime_invoke: fn(P, P, *mut P, *mut P) -> P;
    mono_object_unbox: fn(P) -> P;
    mono_object_new: fn(P, P) -> P;
    mono_class_get_field_from_name: fn(P, *const c_char) -> P;
    mono_field_set_value: fn(P, P, P);
    mono_object_to_string: fn(P, *mut P) -> P;
    mono_string_to_utf8: fn(P) -> *mut c_char;
    mono_add_internal_call: fn(*const c_char, *const c_void);
    mono_gchandle_new: fn(P, c_int) -> u32;
    mono_method_get_unmanaged_thunk: fn(P) -> P;
}

pub struct Mono {
    api: Api,
    domain: P,
    managed: std::path::PathBuf,
}

/// A resolved method: its byte sizes, from the signature.
pub struct Method {
    raw: P,
    /// Per parameter: (value size, byref).
    pub params: Vec<(usize, bool)>,
    pub ret: usize,
}

#[derive(Clone, Copy)]
pub struct Class(P);

/// A managed object pinned by a GC handle for the process's life.
#[derive(Clone, Copy)]
pub struct Obj(P);

impl Obj {
    pub fn ptr(self) -> P {
        self.0
    }
}

fn cstr(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}

impl Mono {
    /// dlopens `<install>/RustDedicated_Data/MonoBleedingEdge/x86_64/libmonobdwgc-2.0.so` and starts
    /// a root domain over `<install>/RustDedicated_Data/Managed` (as RustDedicated does). Once per process.
    pub fn open(install: &Path) -> Result<Mono, String> {
        let data = install.join("RustDedicated_Data");
        let lib = cstr(&data.join("MonoBleedingEdge/x86_64/libmonobdwgc-2.0.so").to_string_lossy());
        // SAFETY: plain dlopen of a path; the result is checked.
        let h = unsafe { dlopen(lib.as_ptr(), RTLD_NOW | RTLD_GLOBAL) };
        if h.is_null() {
            // SAFETY: dlerror returns a NUL-terminated message after a failed dlopen.
            return Err(unsafe { CStr::from_ptr(dlerror()) }.to_string_lossy().into_owned());
        }
        let api = Api::load(h)?;
        let managed = data.join("Managed");
        let (m, etc) = (cstr(&managed.to_string_lossy()), cstr(&data.join("MonoBleedingEdge/etc").to_string_lossy()));
        // Gotcha: UnityPlayer.so passes this; without it Mono rounds every f32 op (CoreCLR-like), not vanilla.
        let mut opt = *b"-O=-float32\0";
        let mut argv = [opt.as_mut_ptr().cast::<c_char>()];
        // SAFETY: Mono's documented embedding sequence; the strings outlive the calls.
        let domain = unsafe {
            if std::env::var_os("RSF_MONO_FLOAT32").is_none() {
                (api.mono_jit_parse_options)(1, argv.as_mut_ptr());
            }
            (api.mono_set_dirs)(m.as_ptr(), etc.as_ptr());
            (api.mono_set_assemblies_path)(m.as_ptr());
            (api.mono_jit_init_version)(c"rsf-mono-oracle".as_ptr(), c"v4.0.30319".as_ptr())
        };
        if domain.is_null() {
            return Err("mono_jit_init_version failed".into());
        }
        Ok(Mono { api, domain, managed })
    }

    /// `Namespace.Type` (nested: `Outer/Inner` is not supported) in `<assembly>.dll`.
    pub fn class(&self, assembly: &str, full: &str) -> Result<Class, String> {
        let path = cstr(&self.managed.join(format!("{assembly}.dll")).to_string_lossy());
        let (ns, name) = full.rsplit_once('.').unwrap_or(("", full));
        let (ns, name) = (cstr(ns), cstr(name));
        // SAFETY: domain is live; Mono returns null on failure, checked below.
        let k = unsafe {
            let asm = (self.api.mono_domain_assembly_open)(self.domain, path.as_ptr());
            if asm.is_null() {
                return Err(format!("can't open {assembly}.dll"));
            }
            let image = (self.api.mono_assembly_get_image)(asm);
            (self.api.mono_class_from_name)(image, ns.as_ptr(), name.as_ptr())
        };
        if k.is_null() { Err(format!("no class {full} in {assembly}")) } else { Ok(Class(k)) }
    }

    /// `desc` as Mono's method descriptions: `Repeat(single,single)`, `ClampPitch`.
    pub fn method(&self, class: Class, desc: &str) -> Result<Method, String> {
        let d = cstr(&format!(":{desc}"));
        // SAFETY: desc and class are valid; the signature walk follows mono_signature_get_params' iterator contract.
        unsafe {
            let md = (self.api.mono_method_desc_new)(d.as_ptr(), 0);
            let raw = (self.api.mono_method_desc_search_in_class)(md, class.0);
            (self.api.mono_method_desc_free)(md);
            if raw.is_null() {
                return Err(format!("no method {desc}"));
            }
            let sig = (self.api.mono_method_signature)(raw);
            let mut params = Vec::new();
            let mut it: P = std::ptr::null_mut();
            loop {
                let t = (self.api.mono_signature_get_params)(sig, &mut it);
                if t.is_null() {
                    break;
                }
                params.push((self.type_size(t), (self.api.mono_type_is_byref)(t) != 0));
            }
            let rt = (self.api.mono_signature_get_return_type)(sig);
            let ret = if (self.api.mono_type_get_type)(rt) == TYPE_VOID { 0 } else { self.type_size(rt) };
            Ok(Method { raw, params, ret })
        }
    }

    fn type_size(&self, t: P) -> usize {
        let mut align = 0u32;
        // SAFETY: t is a MonoType from a live signature.
        unsafe { (self.api.mono_class_value_size)((self.api.mono_class_from_mono_type)(t), &mut align) as usize }
    }

    /// Invokes `m` with one byte blob per parameter (byref slots are written back in place); the
    /// return value's bytes go to `ret`. `this`: null (static), an [`Obj`], or a struct's bytes.
    pub fn call(&self, m: &Method, this: P, args: &mut [&mut [u8]], ret: &mut [u8]) -> Result<(), String> {
        if args.len() != m.params.len() || ret.len() != m.ret {
            return Err(format!("arity: {} args / {} ret bytes for {:?} / {}", args.len(), ret.len(), m.params, m.ret));
        }
        let mut ptrs: Vec<P> = args.iter_mut().map(|a| a.as_mut_ptr().cast()).collect();
        let mut exc: P = std::ptr::null_mut();
        // SAFETY: each pointer addresses a buffer of the parameter's value size (checked by the caller's layout).
        let out = unsafe {
            (self.api.mono_runtime_invoke)(m.raw, this, ptrs.as_mut_ptr(), &mut exc)
        };
        if !exc.is_null() {
            return Err(self.describe(exc));
        }
        if m.ret > 0 {
            // SAFETY: a value-typed return comes back boxed; its payload is m.ret bytes.
            unsafe { std::ptr::copy_nonoverlapping((self.api.mono_object_unbox)(out).cast::<u8>(), ret.as_mut_ptr(), m.ret) };
        }
        Ok(())
    }

    fn describe(&self, exc: P) -> String {
        let mut inner: P = std::ptr::null_mut();
        // SAFETY: exc is a live managed exception object.
        unsafe {
            let s = (self.api.mono_object_to_string)(exc, &mut inner);
            if s.is_null() {
                return "exception (ToString threw)".into();
            }
            let c = (self.api.mono_string_to_utf8)(s);
            let text = CStr::from_ptr(c).to_string_lossy();
            text.lines().next().unwrap_or("exception").to_string()
        }
    }

    /// An uninitialised instance (no constructor runs, as Unity's own deserialiser does), pinned.
    pub fn new_object(&self, class: Class) -> Result<Obj, String> {
        // SAFETY: domain and class are live; the handle pins the object.
        let o = unsafe { (self.api.mono_object_new)(self.domain, class.0) };
        if o.is_null() {
            return Err("mono_object_new failed".into());
        }
        // SAFETY: o is a fresh managed object.
        unsafe { (self.api.mono_gchandle_new)(o, 1) };
        Ok(Obj(o))
    }

    pub fn set_field(&self, class: Class, obj: Obj, name: &str, bytes: &mut [u8]) -> Result<(), String> {
        let n = cstr(name);
        // SAFETY: the field belongs to class (or a base); bytes hold its value type.
        unsafe {
            let f = (self.api.mono_class_get_field_from_name)(class.0, n.as_ptr());
            if f.is_null() {
                return Err(format!("no field {name}"));
            }
            (self.api.mono_field_set_value)(obj.0, f, bytes.as_mut_ptr().cast());
        }
        Ok(())
    }

    /// Routes the engine's internal call `Type::Method` to `f`; before the first call that reaches it.
    pub fn icall(&self, name: &str, f: *const c_void) {
        let n = cstr(name);
        // SAFETY: Mono copies the name; f matches the icall's C ABI (see icalls.rs).
        unsafe { (self.api.mono_add_internal_call)(n.as_ptr(), f) };
    }

    /// The JIT's native entry for `m` (`args…, MonoException**`), for the cost-per-call comparison.
    pub fn thunk(&self, m: &Method) -> P {
        // SAFETY: m is a resolved method.
        unsafe { (self.api.mono_method_get_unmanaged_thunk)(m.raw) }
    }
}
