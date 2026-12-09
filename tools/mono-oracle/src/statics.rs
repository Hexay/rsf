//! Statics for vector replay: `pre.s` keys (`Type.field[.member…]`, the longest prefix naming a
//! class), singletons, and the values a fresh InvokeHandler needs.

use serde_json::Value;

use crate::graph::{Cur, Graph, field_addr};
use crate::mono::P;
use crate::reflect::{Field, Kind};
use crate::value::{Loc, decode};

impl Graph<'_> {
    /// A fresh `SingletonComponent<ty>.Instance` (InvokeHandler: each vector starts with no invokes).
    pub fn singleton(&mut self, ty: &str) -> Result<P, String> {
        let m = self.m;
        let k = m.find_class(ty).ok_or_else(|| format!("no class {ty}"))?;
        let o = m.instance(k, true)?;
        crate::engine::adopt(m, o);
        let f = m.field(k, "Instance").filter(|f| f.is_static).ok_or_else(|| format!("{ty}.Instance"))?;
        let mut bytes = (o as usize).to_ne_bytes();
        m.static_value(&f, &mut bytes, true)?;
        Ok(o)
    }

    /// `o.field = <static key>` (InvokeHandler.profiler = InvokeProfiler.update, as CreateInstance does).
    pub fn link_static(&mut self, o: P, field: &str, key: &str) -> Result<(), String> {
        let m = self.m;
        let (f, _) = self.static_field(key)?;
        let mut bytes = [0u8; 8];
        m.static_value(&f, &mut bytes, false)?;
        let dst = m.field(m.class_of(o), field).ok_or_else(|| format!("no field {field}"))?;
        m.store_ref(o, field_addr(o, dst.offset), usize::from_ne_bytes(bytes) as P);
        Ok(())
    }

    /// Writes static `key`; a null singleton on the path is created (the capture had one).
    pub fn set_static(&mut self, key: &str, v: &Value) -> Result<(), String> {
        let (f, rest) = self.static_field(key)?;
        let m = self.m;
        let n = m.type_size(f.ty).max(8);
        let buf = self.temp(n);
        let at = Loc { owner: std::ptr::null_mut(), addr: buf, ty: f.ty };
        // SAFETY: buf holds the field's size.
        m.static_value(&f, unsafe { std::slice::from_raw_parts_mut(buf, n) }, false)?;
        if rest.is_empty() {
            decode(m, self, at, v)?;
            // SAFETY: as above.
            return m.static_value(&f, unsafe { std::slice::from_raw_parts_mut(buf, n) }, true);
        }
        let Kind::Ref(k) = m.kind(f.ty) else { return Err(format!("{key}: a struct static's member")) };
        if at.read_ptr().is_null() && !v.is_null() && rest[0] != "*" {
            let o = m.instance(k, true)?;
            crate::engine::adopt(m, o);
            let mut bytes = (o as usize).to_ne_bytes();
            m.static_value(&f, &mut bytes, true)?;
            return self.set_at(Cur::Obj(o), &rest, v);
        }
        self.set_at(Cur::Slot(at), &rest, v)
    }

    pub fn get_static(&mut self, key: &str) -> Value {
        let Ok((f, rest)) = self.static_field(key) else { return Value::Null };
        let m = self.m;
        let n = m.type_size(f.ty).max(8);
        let buf = self.temp(n);
        // SAFETY: buf holds the field's size.
        if m.static_value(&f, unsafe { std::slice::from_raw_parts_mut(buf, n) }, false).is_err() {
            return Value::Null;
        }
        self.get_at(Cur::Slot(Loc { owner: std::ptr::null_mut(), addr: buf, ty: f.ty }), &rest)
    }

    fn static_field<'k>(&self, key: &'k str) -> Result<(Field, Vec<&'k str>), String> {
        let parts: Vec<&str> = key.split('.').collect();
        for n in (1..parts.len()).rev() {
            let Some(k) = self.m.find_class(&parts[..n].join(".")) else { continue };
            let f = self.m.field(k, parts[n]).filter(|f| f.is_static).ok_or_else(|| format!("{key}: not a static field"))?;
            return Ok((f, parts[n + 1..].to_vec()));
        }
        Err(format!("{key}: no class"))
    }
}
