//! Unity's own Mono (`libmonobdwgc-2.0.so` from a Rust install), dlopened and embedded in this
//! process. Assemblies are read from the install at runtime; nothing is copied.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};

use crate::api::{Api, dlerror, dlopen};
pub use crate::api::P;

const RTLD_NOW: c_int = 2;
const RTLD_GLOBAL: c_int = 0x100;
/// `MonoTypeEnum::MONO_TYPE_VOID`.
const TYPE_VOID: c_int = 1;

pub struct Mono {
    pub(crate) api: Api,
    pub(crate) domain: P,
    managed: std::path::PathBuf,
}

/// A resolved method: its byte sizes, from the signature.
pub struct Method {
    pub(crate) raw: P,
    /// Per parameter: (value size, byref).
    pub params: Vec<(usize, bool)>,
    pub ret: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Class(pub P);

/// A managed object pinned by a GC handle until [`Mono::unpin_all`] (vector mode, per replay).
#[derive(Clone, Copy)]
pub struct Obj(pub P);

impl Obj {
    pub fn ptr(self) -> P {
        self.0
    }
}

pub(crate) fn cstr(s: &str) -> CString {
    CString::new(s).unwrap_or_default()
}

/// A Mono-owned C string (Mono's allocator; leaked, these are short and rare).
pub(crate) fn owned(c: *const c_char) -> String {
    if c.is_null() {
        return String::new();
    }
    // SAFETY: Mono returns NUL-terminated UTF-8.
    unsafe { CStr::from_ptr(c) }.to_string_lossy().into_owned()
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
            return Err(owned(unsafe { dlerror() }));
        }
        let api = Api::load(h)?;
        // RSF_MONO_MANAGED: an overlay (rsre steptrace's), never written into the install
        let managed = std::env::var_os("RSF_MONO_MANAGED").map_or_else(|| data.join("Managed"), PathBuf::from);
        let (m, etc) = (cstr(&managed.to_string_lossy()), cstr(&data.join("MonoBleedingEdge/etc").to_string_lossy()));
        // Gotcha: UnityPlayer.so passes this; without it Mono rounds every f32 op (CoreCLR-like), not vanilla.
        let mut opts: Vec<CString> = std::env::var("RSF_MONO_OPTS").unwrap_or_default().split_whitespace().map(cstr).collect();
        if std::env::var_os("RSF_MONO_FLOAT32").is_none() {
            opts.push(cstr("-O=-float32"));
        }
        let mut argv: Vec<*mut c_char> = opts.iter().map(|o| o.as_ptr().cast_mut()).collect();
        // as UnityPlayer.so's dllmap: corlib's System.Native P/Invokes (Random's seed, file APIs)
        let native = cstr(&data.join("MonoBleedingEdge/x86_64/libmono-native.so").to_string_lossy());
        // SAFETY: Mono's documented embedding sequence; the strings outlive the calls.
        let domain = unsafe {
            if !argv.is_empty() {
                (api.mono_jit_parse_options)(argv.len() as c_int, argv.as_mut_ptr());
            }
            for dll in [c"System.Native", c"System.Net.Security.Native"] {
                (api.mono_dllmap_insert)(std::ptr::null_mut(), dll.as_ptr(), std::ptr::null(), native.as_ptr(), std::ptr::null());
            }
            (api.mono_set_dirs)(m.as_ptr(), etc.as_ptr());
            (api.mono_set_assemblies_path)(m.as_ptr());
            (api.mono_jit_init_version)(c"rsf-mono-oracle".as_ptr(), c"v4.0.30319".as_ptr())
        };
        if domain.is_null() {
            return Err("mono_jit_init_version failed".into());
        }
        // MONO_UNHANDLED_POLICY_LEGACY: a ctor-less object's finalizer that throws (CompleteTrain.Cleanup) doesn't abort the run
        // SAFETY: the runtime is initialised; the policy is a plain enum.
        unsafe { (api.mono_runtime_unhandled_exception_policy_set)(0) };
        Ok(Mono { api, domain, managed })
    }

    /// `<assembly>.dll`'s image.
    pub fn image(&self, assembly: &str) -> Result<P, String> {
        let path = cstr(&self.managed.join(format!("{assembly}.dll")).to_string_lossy());
        // SAFETY: domain is live; Mono returns null on failure, checked.
        let asm = unsafe { (self.api.mono_domain_assembly_open)(self.domain, path.as_ptr()) };
        if asm.is_null() {
            return Err(format!("can't open {assembly}.dll"));
        }
        // SAFETY: asm is a loaded assembly.
        Ok(unsafe { (self.api.mono_assembly_get_image)(asm) })
    }

    /// `Namespace.Type` (nested: `Outer/Inner` is not supported) in `<assembly>.dll`.
    pub fn class(&self, assembly: &str, full: &str) -> Result<Class, String> {
        let image = self.image(assembly)?;
        let (ns, name) = full.rsplit_once('.').unwrap_or(("", full));
        let (ns, name) = (cstr(ns), cstr(name));
        // SAFETY: image is live; Mono returns null on failure, checked below.
        let k = unsafe { (self.api.mono_class_from_name)(image, ns.as_ptr(), name.as_ptr()) };
        if k.is_null() { Err(format!("no class {full} in {assembly}")) } else { Ok(Class(k)) }
    }

    /// `desc` as Mono's method descriptions: `Repeat(single,single)`, `ClampPitch`.
    pub fn method(&self, class: Class, desc: &str) -> Result<Method, String> {
        let d = cstr(&format!(":{desc}"));
        // SAFETY: desc and class are valid.
        let raw = unsafe {
            let md = (self.api.mono_method_desc_new)(d.as_ptr(), 0);
            let raw = (self.api.mono_method_desc_search_in_class)(md, class.0);
            (self.api.mono_method_desc_free)(md);
            raw
        };
        if raw.is_null() {
            return Err(format!("no method {desc}"));
        }
        Ok(self.method_of(raw))
    }

    pub(crate) fn method_of(&self, raw: P) -> Method {
        let params = self.param_types(raw).into_iter().map(|t| (self.type_size(t), self.is_byref(t))).collect();
        let rt = self.return_type(raw);
        // SAFETY: rt is the method's return MonoType.
        let ret = if unsafe { (self.api.mono_type_get_type)(rt) } == TYPE_VOID { 0 } else { self.type_size(rt) };
        Method { raw, params, ret }
    }

    pub(crate) fn param_types(&self, raw: P) -> Vec<P> {
        let mut out = Vec::new();
        // SAFETY: raw is a resolved method; the walk follows mono_signature_get_params' iterator contract.
        unsafe {
            let sig = (self.api.mono_method_signature)(raw);
            let mut it: P = std::ptr::null_mut();
            loop {
                let t = (self.api.mono_signature_get_params)(sig, &mut it);
                if t.is_null() {
                    break;
                }
                out.push(t);
            }
        }
        out
    }

    pub(crate) fn return_type(&self, raw: P) -> P {
        // SAFETY: raw is a resolved method.
        unsafe { (self.api.mono_signature_get_return_type)((self.api.mono_method_signature)(raw)) }
    }

    pub(crate) fn is_byref(&self, t: P) -> bool {
        // SAFETY: t is a live MonoType.
        unsafe { (self.api.mono_type_is_byref)(t) != 0 }
    }

    pub(crate) fn type_size(&self, t: P) -> usize {
        let mut align = 0u32;
        // SAFETY: t is a live MonoType.
        unsafe { (self.api.mono_class_value_size)((self.api.mono_class_from_mono_type)(t), &mut align) as usize }
    }

    /// Invokes `m` with one byte blob per parameter (byref slots are written back in place); the
    /// return value's bytes go to `ret`. `this`: null (static), an [`Obj`], or a struct's bytes.
    pub fn call(&self, m: &Method, this: P, args: &mut [&mut [u8]], ret: &mut [u8]) -> Result<(), String> {
        if args.len() != m.params.len() || ret.len() != m.ret {
            return Err(format!("arity: {} args / {} ret bytes for {:?} / {}", args.len(), ret.len(), m.params, m.ret));
        }
        let mut ptrs: Vec<P> = args.iter_mut().map(|a| a.as_mut_ptr().cast()).collect();
        let out = self.invoke(m.raw, this, &mut ptrs)?;
        if m.ret > 0 {
            // SAFETY: a value-typed return comes back boxed; its payload is m.ret bytes.
            unsafe { std::ptr::copy_nonoverlapping((self.api.mono_object_unbox)(out).cast::<u8>(), ret.as_mut_ptr(), m.ret) };
        }
        Ok(())
    }

    /// `mono_runtime_invoke`: value-type args by pointer, reference args as the object pointer
    /// itself; the return is boxed (value types) or the object (null for void).
    pub(crate) fn invoke(&self, raw: P, this: P, args: &mut [P]) -> Result<P, String> {
        let mut exc: P = std::ptr::null_mut();
        // SAFETY: the caller lays args out per the method's signature.
        let out = unsafe { (self.api.mono_runtime_invoke)(raw, this, args.as_mut_ptr(), &mut exc) };
        if exc.is_null() { Ok(out) } else { Err(self.describe(exc)) }
    }

    pub(crate) fn describe(&self, exc: P) -> String {
        let mut inner: P = std::ptr::null_mut();
        // SAFETY: exc is a live managed exception object.
        let s = unsafe { (self.api.mono_object_to_string)(exc, &mut inner) };
        if s.is_null() {
            return "exception (ToString threw)".into();
        }
        // SAFETY: s is a live MonoString.
        let text = owned(unsafe { (self.api.mono_string_to_utf8)(s) });
        text.lines().take(8).collect::<Vec<_>>().join(" | ")
    }

    /// An uninitialised instance (no constructor runs, as Unity's own deserialiser does), pinned.
    pub fn new_object(&self, class: Class) -> Result<Obj, String> {
        // SAFETY: domain and class are live; the handle pins the object.
        let o = unsafe { (self.api.mono_object_new)(self.domain, class.0) };
        if o.is_null() {
            return Err("mono_object_new failed".into());
        }
        self.pin(o);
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
