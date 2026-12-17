//! Typed managed storage (`Loc`) and the probe's JSON encoding of it (tools/tap ProbeValue.Append):
//! floats as `"0x…"` bits, enums and ints as numbers, entities as net ids, one-field structs
//! (NetworkableId, TimeSince) as their field, Vector2/3 and Quaternion as bit arrays.

use serde_json::{Value, json};

use crate::mono::{Class, Mono, P};
use crate::reflect::{HEADER, Kind};

/// A storage slot: `addr` holds a value of `ty`, inside `owner` (object or array; null = a buffer
/// this harness owns), for write barriers.
#[derive(Clone, Copy)]
pub struct Loc {
    pub owner: P,
    pub addr: *mut u8,
    pub ty: P,
}

/// Entities by net id, both ways (the graph being replayed).
pub trait Ents {
    fn ent(&self, id: u64, want: Class) -> Option<P>;
    fn base_networkable(&self) -> Option<Class>;
    /// A prebuilt ItemDefinition (itemdefs.rs).
    fn item_def(&self, itemid: i64) -> Option<P>;
    /// A by-value node of `ty` with that `uid` (Item, ItemContainer).
    fn by_uid(&self, ty: &str, uid: u64) -> Option<P>;
}

/// An items reference (docs/net/PROBES.md § Vectors, items): `{"item"|"container": uid}`, `{"itemid": n}`,
/// or a bare itemid where the slot holds an ItemDefinition (an Item's `info`). None: not one of these.
fn item_ref(m: &Mono, ents: &dyn Ents, k: Class, v: &Value) -> Option<Result<P, String>> {
    let is_def = || m.find_class("ItemDefinition").is_some_and(|d| m.is_subclass(k, d));
    let (what, got) = if let Some(uid) = v.get("item").and_then(Value::as_u64) {
        (format!("Item {uid}"), ents.by_uid("Item", uid))
    } else if let Some(uid) = v.get("container").and_then(Value::as_u64) {
        (format!("ItemContainer {uid}"), ents.by_uid("ItemContainer", uid))
    } else if let Some(id) = v.get("itemid").and_then(Value::as_i64).or_else(|| v.as_i64().filter(|_| is_def())) {
        (format!("itemid {id}"), ents.item_def(id))
    } else {
        return None;
    };
    Some(got.ok_or_else(|| format!("{what} not built")))
}

fn bits32(v: &Value) -> Option<u32> {
    let s = v.as_str()?.strip_prefix("0x")?;
    u32::from_str_radix(s, 16).ok()
}

fn bits64(v: &Value) -> Option<u64> {
    let s = v.as_str()?.strip_prefix("0x")?;
    u64::from_str_radix(s, 16).ok()
}

/// Vector-like structs: their float count.
fn floats_of(m: &Mono, k: Class) -> Option<usize> {
    match m.class_name(k).as_str() {
        "Vector3" => Some(3),
        "Quaternion" => Some(4),
        "Vector2" => Some(2),
        _ => None,
    }
}

impl Loc {
    /// The struct field `name` inside this struct-typed slot.
    pub fn sub(self, m: &Mono, name: &str) -> Option<Loc> {
        let Kind::Struct(k) = m.kind(self.ty) else { return None };
        let f = m.field(k, name).filter(|f| !f.is_static)?;
        // SAFETY: an instance field's offset counts the object header a struct's data lacks.
        Some(Loc { owner: self.owner, addr: unsafe { self.addr.add(f.offset - HEADER) }, ty: f.ty })
    }

    pub fn read_ptr(self) -> P {
        // SAFETY: a reference-typed slot.
        unsafe { *(self.addr as *const P) }
    }

    /// This slot's value as [`Mono::invoke`] takes it.
    pub fn arg(self, m: &Mono) -> P {
        if matches!(m.kind(self.ty), Kind::Ref(_) | Kind::Str) { self.read_ptr() } else { self.addr.cast() }
    }
}

/// The one-field struct's field (NetworkableId.Value, TimeSince.time), else None.
fn one_field(m: &Mono, k: Class) -> Option<String> {
    let fs = m.fields(k);
    (fs.len() == 1).then(|| fs[0].0.clone())
}

pub fn encode(m: &Mono, ents: &dyn Ents, at: Loc) -> Value {
    // SAFETY: at addresses a value of at.ty.
    unsafe {
        match m.kind(at.ty) {
            Kind::Bool => json!(*at.addr != 0),
            Kind::Int(1, s) => if s { json!(*(at.addr as *const i8)) } else { json!(*at.addr) },
            Kind::Int(2, s) => if s { json!(*(at.addr as *const i16)) } else { json!(*(at.addr as *const u16)) },
            Kind::Int(4, s) => if s { json!(*(at.addr as *const i32)) } else { json!(*(at.addr as *const u32)) },
            Kind::Int(_, s) => if s { json!(*(at.addr as *const i64)) } else { json!(*(at.addr as *const u64)) },
            Kind::R4 => json!(format!("0x{:08x}", *(at.addr as *const u32))),
            Kind::R8 => json!(format!("0x{:016x}", *(at.addr as *const u64))),
            Kind::Str => {
                let s = at.read_ptr();
                if s.is_null() { Value::Null } else { json!(m.read_string(s)) }
            }
            Kind::Struct(k) => {
                if let Some(n) = floats_of(m, k) {
                    let w = at.addr as *const u32;
                    return Value::Array((0..n).map(|i| json!(format!("0x{:08x}", *w.add(i)))).collect());
                }
                match one_field(m, k).and_then(|f| at.sub(m, &f)) {
                    Some(inner) => encode(m, ents, inner),
                    None => Value::Null,
                }
            }
            Kind::Ref(_) => encode_obj(m, ents, at.read_ptr()),
            Kind::Other(_) => Value::Null,
        }
    }
}

/// An object reference: an entity is its net id, an array or `List<T>` its items; else null.
pub fn encode_obj(m: &Mono, ents: &dyn Ents, o: P) -> Value {
    if o.is_null() {
        return Value::Null;
    }
    let k = m.class_of(o);
    if ents.base_networkable().is_some_and(|b| m.is_subclass(k, b)) {
        let Some(net) = m.field(k, "net") else { return Value::Null };
        // SAFETY: net is an instance field of o.
        let n = unsafe { *(o.cast::<u8>().add(net.offset) as *const P) };
        if n.is_null() {
            return Value::Null;
        }
        let nk = m.class_of(n);
        let Some(id) = m.field(nk, "ID") else { return Value::Null };
        return encode(m, ents, Loc { owner: n, addr: unsafe { n.cast::<u8>().add(id.offset) }, ty: id.ty });
    }
    // an ItemDefinition is its itemid (an Item's `info`, docs/net/PROBES.md § Vectors, items)
    if let Some(d) = m.find_class("ItemDefinition").filter(|d| m.is_subclass(k, *d))
        && let Some(f) = m.field(d, "itemid")
    {
        // SAFETY: itemid is an instance field of o.
        return encode(m, ents, Loc { owner: o, addr: unsafe { o.cast::<u8>().add(f.offset) }, ty: f.ty });
    }
    if crate::dict::is(m, k) {
        return crate::dict::read(m, ents, o);
    }
    match items(m, o) {
        Some(locs) => Value::Array(locs.into_iter().map(|l| encode(m, ents, l)).collect()),
        None => match to_array(m, o) {
            Some(a) => encode_obj(m, ents, a),
            None => Value::Null,
        },
    }
}

/// Another collection's items as an array: its `ToArray()` (Queue<T>), else `CopyTo(T[])` (HashSet<T>) or
/// `CopyTo(T[], 0)` (ListHashSet<T>) sized by `Count`.
fn to_array(m: &Mono, o: P) -> Option<P> {
    let k = m.class_of(o);
    if let Some(f) = m.method_named(k, "ToArray", 0) {
        return m.invoke(f, o, &mut []).ok().filter(|a| !a.is_null());
    }
    let one = m.method_named(k, "CopyTo", 1);
    let copy = one.or_else(|| m.method_named(k, "CopyTo", 2))?;
    let Kind::Ref(ak) = m.kind(m.param_types(copy)[0]) else { return None };
    let r = m.invoke(m.accessor(k, "Count", false)?, o, &mut []).ok()?;
    // SAFETY: Count returns a boxed int.
    let n = unsafe { *(m.unbox(r) as *const i32) };
    let a = m.new_array(m.elem_class(ak), usize::try_from(n).ok()?);
    let mut from = 0i32;
    let args = &mut [a, (&raw mut from).cast()];
    m.invoke(copy, o, if one.is_some() { &mut args[..1] } else { &mut args[..] }).ok()?;
    Some(a)
}

/// The items of an array or `List<T>`, as slots.
pub fn items(m: &Mono, o: P) -> Option<Vec<Loc>> {
    let k = m.class_of(o);
    let name = m.class_name(k);
    let (arr, n) = if name.ends_with("[]") {
        (o, m.array_len(o))
    } else if name.starts_with("List`1") {
        let f = m.field(k, "_items")?;
        let size = m.field(k, "_size")?;
        // SAFETY: List<T>'s backing array and count.
        unsafe { (*(o.cast::<u8>().add(f.offset) as *const P), *(o.cast::<u8>().add(size.offset) as *const i32) as usize) }
    } else {
        return None;
    };
    if arr.is_null() {
        return Some(Vec::new());
    }
    let ety = m.class_type(m.elem_class(m.class_of(arr)));
    Some((0..n.min(m.array_len(arr))).map(|i| Loc { owner: arr, addr: m.array_slot(arr, i), ty: ety }).collect())
}

/// Writes `v` into `at`. Err: an encoding this harness can't build (the path counts as unmodelled).
pub fn decode(m: &Mono, ents: &dyn Ents, at: Loc, v: &Value) -> Result<(), String> {
    let bad = || format!("can't decode {v} as {:?}", m.kind(at.ty));
    // SAFETY: at addresses a value of at.ty.
    unsafe {
        match m.kind(at.ty) {
            Kind::Bool => *at.addr = u8::from(v.as_bool().ok_or_else(bad)?),
            Kind::Int(w, _) => {
                let x = v.as_i64().or_else(|| v.as_u64().map(|u| u as i64)).ok_or_else(bad)?;
                std::ptr::copy_nonoverlapping(x.to_le_bytes().as_ptr(), at.addr, w);
            }
            Kind::R4 => *(at.addr as *mut u32) = bits32(v).ok_or_else(bad)?,
            Kind::R8 => *(at.addr as *mut u64) = bits64(v).ok_or_else(bad)?,
            Kind::Str => {
                let s = if v.is_null() { std::ptr::null_mut() } else { m.new_string(v.as_str().ok_or_else(bad)?) };
                m.store_ref(at.owner, at.addr, s);
            }
            Kind::Struct(k) => {
                if let Some(n) = floats_of(m, k) {
                    let a = v.as_array().filter(|a| a.len() == n).ok_or_else(bad)?;
                    for (i, x) in a.iter().enumerate() {
                        *(at.addr as *mut u32).add(i) = bits32(x).ok_or_else(bad)?;
                    }
                    return Ok(());
                }
                let inner = one_field(m, k).and_then(|f| at.sub(m, &f)).ok_or_else(bad)?;
                decode(m, ents, inner, v)?;
            }
            Kind::Ref(k) => {
                if v.is_null() {
                    m.store_ref(at.owner, at.addr, std::ptr::null_mut());
                } else if let Some(o) = item_ref(m, ents, k, v) {
                    m.store_ref(at.owner, at.addr, o?);
                } else if let Some(id) = v.as_u64().filter(|_| ents.base_networkable().is_some_and(|b| m.is_subclass(k, b) || m.is_subclass(b, k))) {
                    m.store_ref(at.owner, at.addr, if id == 0 { std::ptr::null_mut() } else { ents.ent(id, k).ok_or_else(|| format!("no node {id}"))? });
                } else if let Some(id) = v.as_u64().filter(|_| m.class_flags(k) & crate::absent::INTERFACE != 0) {
                    // no stand-in can be made of an interface
                    let o = ents.ent(id, k).filter(|o| m.isinst(*o, k).is_some());
                    m.store_ref(at.owner, at.addr, o.ok_or_else(|| format!("no node {id} that is a {}", m.class_name(k)))?);
                } else {
                    return Err(bad());
                }
            }
            Kind::Other(_) => return Err(bad()),
        }
    }
    Ok(())
}
