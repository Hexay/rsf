//! `Dictionary<K, V>` as the probe writes it: an object, its keys the key's text (an enum's name).

use serde_json::{Map, Value};

use crate::graph::{Graph, field_addr};
use crate::mono::{Class, Mono, P};
use crate::reflect::Kind;
use crate::value::{Ents, Loc, encode};

pub fn is(m: &Mono, k: Class) -> bool {
    m.class_name(k) == "Dictionary`2"
}

/// The live (key, value) slots, in iteration order.
fn entries(m: &Mono, o: P) -> Option<Vec<(Loc, Loc)>> {
    let k = m.class_of(o);
    let field = |a: &str, b: &str| m.field(k, a).or_else(|| m.field(k, b));
    let (arr, count) = (field("entries", "_entries")?, field("count", "_count")?);
    // SAFETY: the entry array and the used length, instance fields of o.
    let (arr, n) = unsafe { (*(field_addr(o, arr.offset) as *const P), *(field_addr(o, count.offset) as *const i32)) };
    if arr.is_null() {
        return Some(Vec::new());
    }
    let ty = m.class_type(m.elem_class(m.class_of(arr)));
    let mut out = Vec::new();
    for i in 0..usize::try_from(n).ok()? {
        let e = Loc { owner: arr, addr: m.array_slot(arr, i), ty };
        // SAFETY: Entry.hashCode is an int, negative on a removed entry.
        if unsafe { *(e.sub(m, "hashCode")?.addr as *const i32) } >= 0 {
            out.push((e.sub(m, "key")?, e.sub(m, "value")?));
        }
    }
    Some(out)
}

fn key_text(m: &Mono, at: Loc) -> Option<String> {
    match m.kind(at.ty) {
        Kind::Str => Some(m.read_string(at.read_ptr())),
        Kind::Int(..) | Kind::Bool => Some(m.text_of(at.ty, at.addr)),
        _ => None,
    }
}

pub fn read(m: &Mono, ents: &dyn Ents, o: P) -> Value {
    let pairs = entries(m, o).and_then(|es| es.into_iter().map(|(k, v)| Some((key_text(m, k)?, encode(m, ents, v)))).collect());
    pairs.map_or(Value::Null, Value::Object)
}

impl Graph<'_> {
    /// A new `k` holding `vals` at `at`. Keys the old one held come first, in its order: the record sorts them.
    pub(crate) fn write_dict(&mut self, at: Loc, k: Class, vals: &Map<String, Value>) -> Result<(), String> {
        let m = self.m;
        let put = m.method_named(k, "set_Item", 2).ok_or("Dictionary.set_Item")?;
        let types = m.param_types(put);
        let held = if at.read_ptr().is_null() { Vec::new() } else { entries(m, at.read_ptr()).unwrap_or_default() };
        let held: Vec<String> = held.into_iter().filter_map(|(k, _)| key_text(m, k)).filter(|k| vals.contains_key(k)).collect();
        let o = m.instance(k, true)?;
        for key in held.iter().chain(vals.keys().filter(|k| !held.contains(k))) {
            let (ks, vs) = (self.slot(types[0]), self.slot(types[1]));
            self.write_key(ks, key)?;
            self.write(vs, &vals[key])?;
            m.invoke(put, o, &mut [ks.arg(m), vs.arg(m)])?;
        }
        m.store_ref(at.owner, at.addr, o);
        Ok(())
    }

    fn write_key(&mut self, at: Loc, key: &str) -> Result<(), String> {
        let m = self.m;
        let v = match m.kind(at.ty) {
            Kind::Str => Value::from(key),
            Kind::Int(..) => {
                let n = key.parse::<i64>().ok().or_else(|| m.enum_value(m.class_of_type(at.ty), key));
                Value::from(n.ok_or_else(|| format!("dictionary key {key}"))?)
            }
            k => return Err(format!("dictionary keyed by {k:?}")),
        };
        self.write(at, &v)
    }
}
