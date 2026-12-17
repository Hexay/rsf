//! Mono reflection for the vector mode: classes by name, storage kinds, fields, properties and
//! methods up the parent chain. Storage is addressed raw (an object's field at `obj + offset`, a
//! struct's at `data + offset - HEADER`). Objects, arrays and statics: objects.rs.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::mono::{Class, Mono, P, cstr, owned};

/// `MonoObject` header (vtable + sync) before an object's first field.
pub const HEADER: usize = 16;
const FIELD_STATIC: u32 = 0x10;
pub const FIELD_LITERAL: u32 = 0x40;

/// Assemblies searched for a node or static's type, in order.
const ASSEMBLIES: &[&str] =
    &["Assembly-CSharp", "Assembly-CSharp-firstpass", "Rust.Global", "Facepunch.Network", "Facepunch.System", "Facepunch.UnityEngine", "Rust.Data", "UnityEngine.CoreModule", "mscorlib"];

/// A storage's type, enums resolved to their base.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Int(usize, bool),
    R4,
    R8,
    Str,
    Struct(Class),
    Ref(Class),
    Other(i32),
}

impl std::fmt::Debug for Class {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Class({:p})", self.0)
    }
}

#[derive(Clone, Copy)]
pub struct Field {
    pub ty: P,
    pub offset: usize,
    pub raw: P,
    pub is_static: bool,
    pub owner: Class,
    pub flags: u32,
}

thread_local! {
    static CLASSES: RefCell<HashMap<String, Option<Class>>> = RefCell::new(HashMap::new());
}

impl Mono {
    /// A type by its probe name: `ORSwitch`, `ConVar.Server`, `BaseOven+BaseOvenWorkQueue`.
    pub fn find_class(&self, name: &str) -> Option<Class> {
        if let Some(k) = CLASSES.with(|c| c.borrow().get(name).copied()) {
            return k;
        }
        let (outer, nested) = name.split_once('+').map_or((name, None), |(a, b)| (a, Some(b)));
        let mut k = ASSEMBLIES.iter().find_map(|a| self.class(a, outer).ok());
        if k.is_none() && !outer.contains('.') {
            k = crate::typenames::full(self, outer).and_then(|f| self.class("Assembly-CSharp", f).ok());
        }
        if let (Some(o), Some(inner)) = (k, nested) {
            k = self.nested(o, inner);
        }
        // fn names spell a nested type with '.' (`CH47AIBrain.PatrolState`): outer class, then the chain
        if k.is_none() && nested.is_none() {
            k = name.match_indices('.').rev().find_map(|(i, _)| {
                let o = self.find_class(&name[..i])?;
                name[i + 1..].split('.').try_fold(o, |o, n| self.nested(o, n))
            });
        }
        CLASSES.with(|c| c.borrow_mut().insert(name.to_string(), k));
        k
    }

    fn nested(&self, outer: Class, name: &str) -> Option<Class> {
        let mut it: P = std::ptr::null_mut();
        loop {
            // SAFETY: iterator contract of mono_class_get_nested_types.
            let k = unsafe { (self.api.mono_class_get_nested_types)(outer.0, &mut it) };
            if k.is_null() {
                return None;
            }
            if self.class_name(Class(k)) == name {
                return Some(Class(k));
            }
        }
    }

    pub fn class_name(&self, k: Class) -> String {
        // SAFETY: k is a live class.
        owned(unsafe { (self.api.mono_class_get_name)(k.0) })
    }

    pub fn class_of(&self, obj: P) -> Class {
        // SAFETY: obj is a live object.
        Class(unsafe { (self.api.mono_object_get_class)(obj) })
    }

    pub fn parent(&self, k: Class) -> Option<Class> {
        // SAFETY: k is a live class.
        let p = unsafe { (self.api.mono_class_get_parent)(k.0) };
        (!p.is_null()).then_some(Class(p))
    }

    /// ECMA TypeAttributes.
    pub fn class_flags(&self, k: Class) -> u32 {
        // SAFETY: k is a live class.
        unsafe { (self.api.mono_class_get_flags)(k.0) }
    }

    pub fn is_subclass(&self, k: Class, of: Class) -> bool {
        // SAFETY: both live classes.
        unsafe { (self.api.mono_class_is_subclass_of)(k.0, of.0, 0) != 0 }
    }

    pub fn class_type(&self, k: Class) -> P {
        // SAFETY: k is a live class.
        unsafe { (self.api.mono_class_get_type)(k.0) }
    }

    pub fn class_of_type(&self, t: P) -> Class {
        // SAFETY: t is a live MonoType.
        Class(unsafe { (self.api.mono_class_from_mono_type)(t) })
    }

    pub fn kind(&self, t: P) -> Kind {
        // SAFETY: t is a live MonoType.
        let code = unsafe { (self.api.mono_type_get_type)(t) };
        match code {
            0x02 => Kind::Bool,
            0x03 => Kind::Int(2, false),
            0x04 => Kind::Int(1, true),
            0x05 => Kind::Int(1, false),
            0x06 => Kind::Int(2, true),
            0x07 => Kind::Int(2, false),
            0x08 => Kind::Int(4, true),
            0x09 => Kind::Int(4, false),
            0x0a | 0x18 => Kind::Int(8, true),
            0x0b | 0x19 => Kind::Int(8, false),
            0x0c => Kind::R4,
            0x0d => Kind::R8,
            0x0e => Kind::Str,
            0x11 | 0x15 => {
                let k = self.class_of_type(t);
                // SAFETY: k is a live class.
                let (vt, en) = unsafe { ((self.api.mono_class_is_valuetype)(k.0) != 0, (self.api.mono_class_is_enum)(k.0) != 0) };
                if en {
                    // SAFETY: k is an enum class.
                    self.kind(unsafe { (self.api.mono_class_enum_basetype)(k.0) })
                } else if vt {
                    Kind::Struct(k)
                } else {
                    Kind::Ref(k)
                }
            }
            0x12 | 0x14 | 0x1c | 0x1d => Kind::Ref(self.class_of_type(t)),
            c => Kind::Other(c),
        }
    }

    /// A field by name on `k` or a base class.
    pub fn field(&self, k: Class, name: &str) -> Option<Field> {
        let n = cstr(name);
        let mut c = Some(k);
        while let Some(cls) = c {
            // SAFETY: cls is a live class; the field belongs to it.
            unsafe {
                let f = (self.api.mono_class_get_field_from_name)(cls.0, n.as_ptr());
                if !f.is_null() {
                    let ty = (self.api.mono_field_get_type)(f);
                    let flags = (self.api.mono_field_get_flags)(f);
                    let is_static = flags & FIELD_STATIC != 0;
                    // Gotcha: the lookup searches bases itself, so the owner (statics' vtable) is the field's parent, not cls.
                    let owner = Class((self.api.mono_field_get_parent)(f));
                    return Some(Field { ty, offset: (self.api.mono_field_get_offset)(f) as usize, raw: f, is_static, owner, flags });
                }
            }
            c = self.parent(cls);
        }
        None
    }

    /// The instance fields of `k` and its bases.
    pub fn fields(&self, k: Class) -> Vec<(String, Field)> {
        let mut out = Vec::new();
        let mut c = Some(k);
        while let Some(cls) = c {
            let mut it: P = std::ptr::null_mut();
            loop {
                // SAFETY: iterator contract of mono_class_get_fields.
                let f = unsafe { (self.api.mono_class_get_fields)(cls.0, &mut it) };
                if f.is_null() {
                    break;
                }
                // SAFETY: f is a live field of cls.
                let name = owned(unsafe { (self.api.mono_field_get_name)(f) });
                if let Some(fd) = self.field(cls, &name).filter(|fd| !fd.is_static) {
                    out.push((name, fd));
                }
            }
            c = self.parent(cls);
        }
        out
    }

    /// A property's getter (`set`: setter) on `k` or a base class.
    pub fn accessor(&self, k: Class, name: &str, set: bool) -> Option<P> {
        let n = cstr(name);
        let mut c = Some(k);
        while let Some(cls) = c {
            // SAFETY: cls is a live class.
            unsafe {
                let p = (self.api.mono_class_get_property_from_name)(cls.0, n.as_ptr());
                if !p.is_null() {
                    let m = if set { (self.api.mono_property_get_set_method)(p) } else { (self.api.mono_property_get_get_method)(p) };
                    return (!m.is_null()).then_some(m);
                }
            }
            c = self.parent(cls);
        }
        None
    }

    /// A method by name and parameter count on `k` or a base class.
    pub fn method_named(&self, k: Class, name: &str, params: i32) -> Option<P> {
        let n = cstr(name);
        let mut c = Some(k);
        while let Some(cls) = c {
            // SAFETY: cls is a live class.
            let m = unsafe { (self.api.mono_class_get_method_from_name)(cls.0, n.as_ptr(), params) };
            if !m.is_null() {
                return Some(m);
            }
            c = self.parent(cls);
        }
        None
    }

    /// Every overload named `name` on `k` and its bases, most derived first.
    pub fn methods_named(&self, k: Class, name: &str) -> Vec<P> {
        let mut out = Vec::new();
        let mut c = Some(k);
        while let Some(cls) = c {
            let mut it: P = std::ptr::null_mut();
            loop {
                // SAFETY: iterator contract of mono_class_get_methods.
                let m = unsafe { (self.api.mono_class_get_methods)(cls.0, &mut it) };
                if m.is_null() {
                    break;
                }
                // SAFETY: m is a live method.
                if owned(unsafe { (self.api.mono_method_get_name)(m) }) == name {
                    out.push(m);
                }
            }
            c = self.parent(cls);
        }
        out
    }

    /// Names of `k`'s own fields that method `m`'s IL loads (`ldfld`/`ldflda` on a FieldDef token).
    /// A byte scan, not a decoder: an operand that looks like one can add a name, never drop one.
    pub fn fields_loaded(&self, k: Class, m: P) -> Vec<String> {
        // SAFETY: m is a live method; a method without a body (icall, abstract) has a null header.
        let code = unsafe {
            let h = (self.api.mono_method_get_header)(m);
            if h.is_null() {
                return Vec::new();
            }
            let (mut size, mut stack) = (0u32, 0u32);
            let c = (self.api.mono_method_header_get_code)(h, &mut size, &mut stack);
            if c.is_null() { &[][..] } else { std::slice::from_raw_parts(c, size as usize) }
        };
        let mut out = Vec::new();
        for w in code.windows(5) {
            if matches!(w[0], 0x7B | 0x7C) && w[4] == 0x04 {
                let token = u32::from_le_bytes([w[1], w[2], w[3], w[4]]);
                // SAFETY: k is a live class; Mono returns null for a token not in its table.
                let f = unsafe { (self.api.mono_class_get_field)(k.0, token) };
                if !f.is_null() {
                    // SAFETY: f is a live field.
                    out.push(owned(unsafe { (self.api.mono_field_get_name)(f) }));
                }
            }
        }
        out
    }

    pub fn param_names(&self, m: P) -> Vec<String> {
        let n = self.param_types(m).len();
        let mut names: Vec<*const std::ffi::c_char> = vec![std::ptr::null(); n];
        // SAFETY: names has one slot per parameter.
        unsafe { (self.api.mono_method_get_param_names)(m, names.as_mut_ptr()) };
        names.into_iter().map(owned).collect()
    }

}
