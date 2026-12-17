//! The Mono embedding API this harness uses, resolved by dlsym from the install's libmono.

use std::ffi::{c_char, c_int, c_void};

pub type P = *mut c_void;

unsafe extern "C" {
    pub fn dlopen(file: *const c_char, mode: c_int) -> P;
    fn dlsym(handle: P, name: *const c_char) -> P;
    pub fn dlerror() -> *const c_char;
}

macro_rules! api {
    ($($name:ident: fn($($a:ty),*) $(-> $r:ty)?;)*) => {
        pub struct Api { $(pub $name: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl Api {
            pub fn load(h: P) -> Result<Api, String> {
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
    mono_dllmap_insert: fn(P, *const c_char, *const c_char, *const c_char, *const c_char);
    mono_jit_init_version: fn(*const c_char, *const c_char) -> P;
    mono_runtime_unhandled_exception_policy_set: fn(c_int);
    mono_domain_assembly_open: fn(P, *const c_char) -> P;
    mono_assembly_get_image: fn(P) -> P;
    mono_class_from_name: fn(P, *const c_char, *const c_char) -> P;
    mono_method_desc_new: fn(*const c_char, c_int) -> P;
    mono_method_desc_search_in_class: fn(P, P) -> P;
    mono_method_desc_free: fn(P);
    mono_method_signature: fn(P) -> P;
    mono_method_get_param_names: fn(P, *mut *const c_char);
    mono_class_get_method_from_name: fn(P, *const c_char, c_int) -> P;
    mono_class_get_methods: fn(P, *mut P) -> P;
    mono_method_get_name: fn(P) -> *const c_char;
    mono_signature_get_return_type: fn(P) -> P;
    mono_signature_get_params: fn(P, *mut P) -> P;
    mono_type_get_type: fn(P) -> c_int;
    mono_type_is_byref: fn(P) -> c_int;
    mono_class_from_mono_type: fn(P) -> P;
    mono_class_get_type: fn(P) -> P;
    mono_type_get_object: fn(P, P) -> P;
    mono_value_box: fn(P, P, P) -> P;
    mono_class_value_size: fn(P, *mut u32) -> c_int;
    mono_class_get_flags: fn(P) -> u32;
    mono_class_get_parent: fn(P) -> P;
    mono_class_get_name: fn(P) -> *const c_char;
    mono_class_get_namespace: fn(P) -> *const c_char;
    mono_class_get: fn(P, u32) -> P;
    mono_image_get_table_rows: fn(P, c_int) -> c_int;
    mono_class_is_valuetype: fn(P) -> c_int;
    mono_class_is_enum: fn(P) -> c_int;
    mono_class_enum_basetype: fn(P) -> P;
    mono_class_get_element_class: fn(P) -> P;
    mono_class_is_subclass_of: fn(P, P, c_int) -> c_int;
    mono_class_get_fields: fn(P, *mut P) -> P;
    mono_class_get_property_from_name: fn(P, *const c_char) -> P;
    mono_class_get_nested_types: fn(P, *mut P) -> P;
    mono_class_vtable: fn(P, P) -> P;
    mono_property_get_get_method: fn(P) -> P;
    mono_property_get_set_method: fn(P) -> P;
    mono_runtime_invoke: fn(P, P, *mut P, *mut P) -> P;
    mono_object_unbox: fn(P) -> P;
    mono_object_new: fn(P, P) -> P;
    mono_object_get_class: fn(P) -> P;
    mono_object_isinst: fn(P, P) -> P;
    mono_class_get_field_from_name: fn(P, *const c_char) -> P;
    mono_field_get_type: fn(P) -> P;
    mono_field_get_offset: fn(P) -> u32;
    mono_field_get_flags: fn(P) -> u32;
    mono_field_get_name: fn(P) -> *const c_char;
    mono_field_get_parent: fn(P) -> P;
    mono_field_set_value: fn(P, P, P);
    mono_field_static_get_value: fn(P, P, P);
    mono_field_static_set_value: fn(P, P, P);
    mono_array_new: fn(P, P, usize) -> P;
    mono_array_length: fn(P) -> usize;
    mono_array_addr_with_size: fn(P, c_int, usize) -> *mut c_char;
    mono_array_element_size: fn(P) -> c_int;
    mono_gc_wbarrier_generic_store: fn(P, P);
    mono_string_new: fn(P, *const c_char) -> P;
    mono_object_to_string: fn(P, *mut P) -> P;
    mono_string_to_utf8: fn(P) -> *mut c_char;
    mono_add_internal_call: fn(*const c_char, *const c_void);
    mono_gchandle_new_v2: fn(P, c_int) -> P;
    mono_gchandle_free_v2: fn(P);
    mono_method_get_unmanaged_thunk: fn(P) -> P;
    mono_method_get_header: fn(P) -> P;
    mono_method_header_get_code: fn(P, *mut u32, *mut u32) -> *const u8;
    mono_class_get_field: fn(P, u32) -> P;
}
