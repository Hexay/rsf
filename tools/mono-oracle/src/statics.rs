//! Statics for vector replay: `pre.s` keys (`Type.member[.member…]`, the longest prefix naming a
//! class), singletons, and the values a fresh InvokeHandler needs. The next vector finds them as they were.

use serde_json::Value;

use crate::graph::{Cur, Graph, NO_SETTER, field_addr};
use crate::mono::{Class, P};
use crate::reflect::{Field, Kind};
use crate::value::Loc;

/// The static a key starts at, and the path from there.
enum Root {
    Field(Field),
    /// Its getter.
    Prop(Class, P),
}

impl Drop for Graph<'_> {
    fn drop(&mut self) {
        // the control: what a run that leaves them gives
        if std::env::var_os("RSF_ORACLE_KEEP_STATICS").is_some() {
            return;
        }
        while let Some((f, mut old)) = self.replaced.pop() {
            // it was read with the same call, so it can be written
            _ = self.m.static_value(&f, &mut old, true);
        }
    }
}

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
        let (Root::Field(f), _) = self.root(key)? else { return Err(format!("{key}: a property")) };
        let src = self.static_slot(&f)?;
        let dst = m.field(m.class_of(o), field).ok_or_else(|| format!("no field {field}"))?;
        m.store_ref(o, field_addr(o, dst.offset), src.read_ptr());
        Ok(())
    }

    /// Writes static `key`; a null singleton on the path is created (the capture had one).
    pub fn set_static(&mut self, key: &str, v: &Value) -> Result<(), String> {
        let m = self.m;
        let (f, rest) = match self.root(key)? {
            (Root::Field(f), rest) => (f, rest),
            (Root::Prop(k, get), rest) => return self.set_static_prop(k, get, &rest, key, v),
        };
        let at = self.static_slot(&f)?;
        if rest.is_empty() {
            // a collection is written as a new one, so the old one stays as it was
            if matches!(m.kind(f.ty), Kind::Ref(_)) && !v.is_object() {
                m.store_ref(at.owner, at.addr, std::ptr::null_mut());
            }
            self.write(at, v)?;
            return self.put_static(&f, at);
        }
        let Kind::Ref(k) = m.kind(f.ty) else { return Err(format!("{key}: a struct static's member")) };
        if at.read_ptr().is_null() && !v.is_null() && rest[0] != "*" {
            let o = m.instance(k, true)?;
            crate::engine::adopt(m, o);
            m.store_ref(at.owner, at.addr, o);
            self.put_static(&f, at)?;
            return self.set_at(Cur::Obj(o), &rest, v);
        }
        self.set_at(Cur::Slot(at), &rest, v)
    }

    /// A static property: one the engine answers (Time.deltaTime, from the vector's clock) needs no write; an
    /// `Instance` is the last of the class's `instances`, made when there is none (TOD_Sky).
    fn set_static_prop(&mut self, k: Class, get: P, rest: &[&str], key: &str, v: &Value) -> Result<(), String> {
        let m = self.m;
        if rest.is_empty() {
            return if self.get_static(key) == *v { Ok(()) } else { Err(format!("{key}{NO_SETTER}")) };
        }
        let mut o = m.invoke(get, std::ptr::null_mut(), &mut [])?;
        if o.is_null() {
            if v.is_null() {
                return Ok(());
            }
            let list = m.field(k, "instances").filter(|f| f.is_static).ok_or_else(|| format!("{key}: no instance"))?;
            let at = self.slot(list.ty);
            let one = self.ensure_items(at, 1)?[0];
            crate::engine::adopt(m, one.read_ptr());
            self.put_static(&list, at)?;
            o = m.invoke(get, std::ptr::null_mut(), &mut [])?;
            if o.is_null() {
                return Err(format!("{key}: no instance"));
            }
        }
        self.set_at(Cur::Obj(o), rest, v)
    }

    pub fn get_static(&mut self, key: &str) -> Value {
        let Ok((root, rest)) = self.root(key) else { return Value::Null };
        let cur = match root {
            Root::Field(f) => self.static_slot(&f).map(Cur::Slot),
            Root::Prop(_, get) => self.get_prop(Cur::Obj(std::ptr::null_mut()), get),
        };
        cur.map_or(Value::Null, |cur| self.get_at(cur, &rest))
    }

    /// `f`'s value in a buffer of its own.
    fn static_slot(&mut self, f: &Field) -> Result<Loc, String> {
        let at = self.slot(f.ty);
        // SAFETY: slot made the buffer at least the type's size.
        let buf = unsafe { std::slice::from_raw_parts_mut(at.addr, self.m.type_size(f.ty).max(8)) };
        self.m.static_value(f, buf, false)?;
        Ok(at)
    }

    /// Sets `f` to the value at `at`, keeping the first old one for the end of the vector.
    fn put_static(&mut self, f: &Field, at: Loc) -> Result<(), String> {
        let m = self.m;
        let n = m.type_size(f.ty).max(8);
        if !self.replaced.iter().any(|(g, _)| g.raw == f.raw) {
            let old = self.static_slot(f)?;
            if matches!(m.kind(f.ty), Kind::Ref(_) | Kind::Str) && !old.read_ptr().is_null() {
                // Gotcha: nothing else refers to it until it is put back
                m.pin(old.read_ptr());
            }
            // SAFETY: static_slot's buffer holds n bytes.
            self.replaced.push((*f, unsafe { std::slice::from_raw_parts(old.addr, n) }.to_vec()));
        }
        // SAFETY: at is a slot of f's type.
        m.static_value(f, unsafe { std::slice::from_raw_parts_mut(at.addr, n) }, true)
    }

    fn root<'k>(&self, key: &'k str) -> Result<(Root, Vec<&'k str>), String> {
        let m = self.m;
        let parts: Vec<&str> = key.split('.').collect();
        for n in (1..parts.len()).rev() {
            let Some(k) = m.find_class(&parts[..n].join(".")) else { continue };
            let field = m.field(k, parts[n]).filter(|f| f.is_static).map(Root::Field);
            let root = field.or_else(|| m.accessor(k, parts[n], false).map(|get| Root::Prop(k, get)));
            return Ok((root.ok_or_else(|| format!("{key}: not a static field or property"))?, parts[n + 1..].to_vec()));
        }
        Err(format!("{key}: no class"))
    }
}
