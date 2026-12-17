//! Whole values and collections for vector replay: arrays and `List<T>` filled item by item,
//! empty collections of other kinds matched by `Count`.

use serde_json::Value;

use crate::graph::{Graph, field_addr};
use crate::mono::P;
use crate::reflect::Kind;
use crate::value::{Loc, decode};

impl Graph<'_> {
    /// A whole value at `at`: a list fills an array or `List<T>` item by item; `[]` also matches
    /// any other empty collection (Queue, HashSet, …); else [`decode`].
    pub(crate) fn write(&mut self, at: Loc, v: &Value) -> Result<(), String> {
        let m = self.m;
        if let (Some(vals), Kind::Ref(k)) = (v.as_array(), m.kind(at.ty)) {
            let name = m.class_name(k);
            if name.ends_with("[]") || name.starts_with("List`1") {
                let slots = self.ensure_items(at, vals.len())?;
                return slots.into_iter().zip(vals).try_for_each(|(s, x)| self.write(s, x));
            }
            if at.read_ptr().is_null() {
                let o = m.instance(k, true)?;
                m.store_ref(at.owner, at.addr, o);
            }
            return self.refill(at.read_ptr(), vals);
        }
        if let (Some(vals), Kind::Ref(k)) = (v.as_object(), m.kind(at.ty))
            && crate::dict::is(m, k)
        {
            return self.write_dict(at, k, vals);
        }
        decode(m, self, at, v)
    }

    /// A zeroed temporary of type `ty`.
    pub(crate) fn slot(&mut self, ty: P) -> Loc {
        Loc { owner: std::ptr::null_mut(), addr: self.temp(self.m.type_size(ty).max(8)), ty }
    }

    /// Another collection (Queue<T>, HashSet<T>, …) cleared and refilled by its Enqueue or Add.
    fn refill(&mut self, coll: P, vals: &[Value]) -> Result<(), String> {
        let m = self.m;
        let k = m.class_of(coll);
        let name = m.class_name(k);
        let clear = m.method_named(k, "Clear", 0).ok_or_else(|| format!("{name}: no Clear"))?;
        m.invoke(clear, coll, &mut [])?;
        if vals.is_empty() {
            return Ok(());
        }
        let add = m.method_named(k, "Enqueue", 1).or_else(|| m.method_named(k, "Add", 1)).ok_or_else(|| format!("{name}: no Enqueue/Add"))?;
        let ty = m.param_types(add)[0];
        for x in vals {
            let at = self.slot(ty);
            decode(m, self, at, x)?;
            m.invoke(add, coll, &mut [at.arg(m)])?;
        }
        Ok(())
    }

    /// The array or `List<T>` at `at`, made `n` long (new non-entity items constructed), as item slots.
    pub(crate) fn ensure_items(&mut self, at: Loc, n: usize) -> Result<Vec<Loc>, String> {
        let m = self.m;
        let Kind::Ref(k) = m.kind(at.ty) else { return Err("`*` on a non-reference".into()) };
        let name = m.class_name(k);
        let mut coll = at.read_ptr();
        let arr = if name.ends_with("[]") {
            if coll.is_null() || m.array_len(coll) != n {
                coll = m.new_array(m.elem_class(k), n);
                m.store_ref(at.owner, at.addr, coll);
            }
            coll
        } else if name.starts_with("List`1") {
            if coll.is_null() {
                coll = m.instance(k, true)?;
                m.store_ref(at.owner, at.addr, coll);
            }
            let lk = m.class_of(coll);
            let (itf, sz) = (m.field(lk, "_items").ok_or("List._items")?, m.field(lk, "_size").ok_or("List._size")?);
            let mut a = Loc { owner: coll, addr: field_addr(coll, itf.offset), ty: itf.ty }.read_ptr();
            if a.is_null() || m.array_len(a) < n {
                let Kind::Ref(ak) = m.kind(itf.ty) else { return Err("List._items type".into()) };
                a = m.new_array(m.elem_class(ak), n);
                m.store_ref(coll, field_addr(coll, itf.offset), a);
            }
            // SAFETY: List<T>._size is an int field.
            unsafe { *(field_addr(coll, sz.offset) as *mut i32) = n as i32 };
            a
        } else {
            return Err(format!("`*` over {name}"));
        };
        let ety = m.class_type(m.elem_class(m.class_of(arr)));
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let s = Loc { owner: arr, addr: m.array_slot(arr, i), ty: ety };
            if let Kind::Ref(ik) = m.kind(ety)
                && s.read_ptr().is_null()
                && !self.is_entity_class(ik)
                && m.class_name(ik) != "String"
            {
                let o = m.instance(ik, true).or_else(|_| m.instance(ik, false))?;
                m.store_ref(arr, s.addr, o);
            }
            out.push(s);
        }
        Ok(out)
    }
}
