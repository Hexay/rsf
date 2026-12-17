//! Managed objects for the vector mode: instances (pinned), arrays, reference stores through the
//! write barrier, class init, statics, strings.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::mono::{Class, Mono, P, cstr, owned};
use crate::reflect::{FIELD_LITERAL, Field, Kind};

thread_local! {
    static PINS: RefCell<Vec<P>> = const { RefCell::new(Vec::new()) };
    /// Instances made without their ctor: their initialiser-made fields are null.
    static RAW: RefCell<std::collections::HashSet<usize>> = RefCell::new(std::collections::HashSet::new());
}

/// Whether `o` was made by [`Mono::instance`] without its ctor.
pub fn raw(o: P) -> bool {
    RAW.with(|r| r.borrow().contains(&(o as usize)))
}

impl Mono {
    /// A pinned new instance; `ctor`: its parameterless constructor runs (field initialisers).
    pub fn instance(&self, k: Class, ctor: bool) -> Result<P, String> {
        self.class_init(k)?;
        let o = self.new_object(k)?.ptr();
        if ctor && let Some(m) = self.method_named(k, ".ctor", 0) {
            self.invoke(m, o, &mut [])?;
        } else {
            RAW.with(|r| r.borrow_mut().insert(o as usize));
        }
        Ok(o)
    }

    /// A pinned new `elem[n]`.
    pub fn new_array(&self, elem: Class, n: usize) -> P {
        // SAFETY: domain and class are live.
        let a = unsafe { (self.api.mono_array_new)(self.domain, elem.0, n) };
        self.pin(a);
        a
    }

    /// Pins `o` until [`Mono::unpin_all`].
    /// Gotcha: Unity's Mono hands out handles as pointers; the u32 API truncates them, so
    /// `mono_gchandle_free` on one segfaults. Pins use the v2 pair.
    pub fn pin(&self, o: P) {
        // SAFETY: o is a live managed object.
        let h = unsafe { (self.api.mono_gchandle_new_v2)(o, 1) };
        PINS.with(|p| p.borrow_mut().push(h));
    }

    /// Releases every pin so far: the previous replay's graph becomes collectable.
    pub fn unpin_all(&self) {
        for h in PINS.with(|p| std::mem::take(&mut *p.borrow_mut())) {
            // SAFETY: h came from mono_gchandle_new_v2 and is freed once.
            unsafe { (self.api.mono_gchandle_free_v2)(h) };
        }
        RAW.with(|r| r.borrow_mut().clear());
    }

    pub fn array_len(&self, a: P) -> usize {
        // SAFETY: a is a live array.
        unsafe { (self.api.mono_array_length)(a) }
    }

    /// Element `i`'s storage.
    pub fn array_slot(&self, a: P, i: usize) -> *mut u8 {
        // SAFETY: a is a live array and i < its length (callers check).
        unsafe {
            let size = (self.api.mono_array_element_size)(self.class_of(a).0);
            (self.api.mono_array_addr_with_size)(a, size, i).cast()
        }
    }

    pub fn elem_class(&self, array_class: Class) -> Class {
        // SAFETY: an array class.
        Class(unsafe { (self.api.mono_class_get_element_class)(array_class.0) })
    }

    /// Stores reference `v` at `slot` inside `owner` (an object or array; null = a buffer we own).
    pub fn store_ref(&self, owner: P, slot: *mut u8, v: P) {
        // SAFETY: slot addresses a reference-typed storage inside owner.
        unsafe {
            if owner.is_null() {
                *(slot as *mut P) = v;
            } else {
                (self.api.mono_gc_wbarrier_generic_store)(slot.cast(), v);
            }
        }
    }

    /// Runs `k`'s static ctor through managed code (`RuntimeHelpers.RunClassConstructor`), so a
    /// throwing cctor is an Err here. Gotcha: the embedding API's static get/set runs it too, but
    /// aborts the process when it throws.
    pub fn class_init(&self, k: Class) -> Result<(), String> {
        thread_local! {
            static DONE: RefCell<HashMap<Class, Result<(), String>>> = RefCell::new(HashMap::new());
        }
        if let Some(r) = DONE.with(|d| d.borrow().get(&k).cloned()) {
            return r;
        }
        let r = (|| {
            let rh = self.find_class("System.Runtime.CompilerServices.RuntimeHelpers").ok_or("no RuntimeHelpers")?;
            let run = self.method_named(rh, "RunClassConstructor", 1).ok_or("no RunClassConstructor")?;
            let mut handle = self.class_type(k);
            self.invoke(run, std::ptr::null_mut(), &mut [(&raw mut handle).cast()]).map(|_| ())
        })();
        DONE.with(|d| d.borrow_mut().insert(k, r.clone()));
        r
    }

    /// Enum `k`'s value for `names` (one member, or `A, B` flags OR-ed), from its literal fields.
    pub fn enum_value(&self, k: Class, names: &str) -> Option<i64> {
        // SAFETY: k is a live class.
        if unsafe { (self.api.mono_class_is_enum)(k.0) } == 0 {
            return None;
        }
        // SAFETY: domain and class are live; an enum has no cctor to run.
        let vt = unsafe { (self.api.mono_class_vtable)(self.domain, k.0) };
        names.split(',').map(str::trim).try_fold(0i64, |acc, n| {
            let f = self.field(k, n).filter(|f| f.is_static && f.flags & FIELD_LITERAL != 0)?;
            let mut buf = [0u8; 8];
            // SAFETY: a literal's static get writes at most 8 bytes for an enum's integral base type.
            unsafe { (self.api.mono_field_static_get_value)(vt, f.raw, buf.as_mut_ptr().cast()) };
            let Kind::Int(w, signed) = self.kind(f.ty) else { return None };
            let mut b = [0u8; 8];
            b[..w].copy_from_slice(&buf[..w]);
            let raw = i64::from_le_bytes(b);
            let x = if signed && w < 8 { (raw << (64 - 8 * w)) >> (64 - 8 * w) } else { raw };
            Some(acc | x)
        })
    }

    /// Static field `f`'s value copied into `buf` (`set`: written from `buf`).
    pub fn static_value(&self, f: &Field, buf: &mut [u8], set: bool) -> Result<(), String> {
        if f.flags & FIELD_LITERAL != 0 {
            return Err("a const".into());
        }
        self.class_init(f.owner)?;
        // SAFETY: domain and class are live, its cctor has run.
        let vt = unsafe { (self.api.mono_class_vtable)(self.domain, f.owner.0) };
        if vt.is_null() {
            return Err("no vtable".into());
        }
        // Gotcha: set takes a reference-typed value as the object pointer itself, get writes it into buf.
        let by_ref = matches!(self.kind(f.ty), Kind::Ref(_) | Kind::Str);
        // SAFETY: buf is the field's size.
        unsafe {
            if set && by_ref {
                (self.api.mono_field_static_set_value)(vt, f.raw, *(buf.as_ptr() as *const P))
            } else if set {
                (self.api.mono_field_static_set_value)(vt, f.raw, buf.as_mut_ptr().cast())
            } else {
                (self.api.mono_field_static_get_value)(vt, f.raw, buf.as_mut_ptr().cast())
            }
        }
        Ok(())
    }

    /// A pinned new string.
    pub fn new_string(&self, s: &str) -> P {
        let c = cstr(s);
        // SAFETY: domain is live; the handle pins the string.
        // SAFETY: domain is live.
        let o = unsafe { (self.api.mono_string_new)(self.domain, c.as_ptr()) };
        self.pin(o);
        o
    }

    pub fn read_string(&self, s: P) -> String {
        // SAFETY: s is a live MonoString.
        owned(unsafe { (self.api.mono_string_to_utf8)(s) })
    }

    /// `ToString()` of the value of type `ty` at `at`: an enum's name.
    pub fn text_of(&self, ty: P, at: *mut u8) -> String {
        // SAFETY: at holds a value of ty; the box is used at once.
        let boxed = unsafe { (self.api.mono_value_box)(self.domain, self.class_of_type(ty).0, at.cast()) };
        self.describe(boxed)
    }

    pub fn unbox(&self, o: P) -> *mut u8 {
        // SAFETY: o is a boxed value type.
        unsafe { (self.api.mono_object_unbox)(o).cast() }
    }
}
