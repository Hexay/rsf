//! Probes name a type without its namespace (`Cow` for `Rust.Ai.Gen2.Cow`, `EngineStorage` for
//! `Rust.Modular.EngineStorage`): Assembly-CSharp's typedefs by short name, used when that name is unique.

use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::OnceLock;

use crate::mono::Mono;

const MONO_TABLE_TYPEDEF: i32 = 2;
const TYPEDEF_TOKEN: u32 = 0x0200_0000;

/// Short name → `Namespace.Name`, only names one namespaced type has.
fn table(m: &Mono) -> &'static HashMap<String, String> {
    static T: OnceLock<HashMap<String, String>> = OnceLock::new();
    T.get_or_init(|| {
        let Ok(image) = m.image("Assembly-CSharp") else { return HashMap::new() };
        let mut by: HashMap<String, Vec<String>> = HashMap::new();
        // SAFETY: image is live; row i's class is token TYPEDEF|i (1-based); names are NUL-terminated.
        unsafe {
            for i in 1..=(m.api.mono_image_get_table_rows)(image, MONO_TABLE_TYPEDEF) as u32 {
                let k = (m.api.mono_class_get)(image, TYPEDEF_TOKEN | i);
                if k.is_null() {
                    continue;
                }
                let ns = CStr::from_ptr((m.api.mono_class_get_namespace)(k)).to_string_lossy().into_owned();
                let name = CStr::from_ptr((m.api.mono_class_get_name)(k)).to_string_lossy().into_owned();
                if !ns.is_empty() {
                    by.entry(name.clone()).or_default().push(format!("{ns}.{name}"));
                }
            }
        }
        by.into_iter().filter(|(_, v)| v.len() == 1).map(|(k, mut v)| (k, v.remove(0))).collect()
    })
}

/// The namespaced name of short type name `name`, if unique.
pub fn full(m: &Mono, name: &str) -> Option<&'static str> {
    table(m).get(name).map(String::as_str)
}
