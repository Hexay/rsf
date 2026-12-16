//! A vector's `pre` as live managed objects: one instance per node (ctor run, a fake native
//! pointer so `UnityEngine.Object == null` holds, a `Networkable` carrying the net id), every
//! recorded member path written, then read back after the call. Paths follow docs/net/PROBES.md
//! § Vectors: `a.b.c` members (field, else property), `*` over an array or `List<T>`.
//! Statics: statics.rs; whole values and collections: collections.rs.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::mono::{Class, Mono, P};
use crate::reflect::{Field, Kind};
use crate::value::{Ents, Loc, decode, encode, encode_obj, items};

/// Where a walk stands: an object, or a slot (a struct in place, or a reference to follow).
#[derive(Clone, Copy)]
pub(crate) enum Cur {
    Obj(P),
    Slot(Loc),
}

pub struct Graph<'m> {
    pub m: &'m Mono,
    by_id: RefCell<HashMap<u64, P>>,
    /// The id-less `this` (a component such as AIBrainSenses), when the vector has one.
    pub anon: Option<P>,
    base_networkable: Option<Class>,
    /// Buffers backing temporaries (property values, static values); live for the graph's life.
    arena: Vec<Box<[u64]>>,
    /// itemid → ItemDefinition, built before any field is set (itemdefs.rs).
    pub(crate) defs: HashMap<i64, P>,
    /// (type, uid) → a by-value node (Item, ItemContainer): what `{"item": uid}` args name.
    pub(crate) by_uid: HashMap<(String, u64), P>,
    /// [`Ents::ent`] made a stand-in.
    stood: Cell<bool>,
    /// The fields that hold one: `Type.path`, `static key` or `arg name`, and the path.
    pub(crate) stand_ins: Vec<(String, String)>,
    /// What stand-ins hold, and the classes they may have (standins.rs).
    pub(crate) fill: crate::standins::Fill,
    pub(crate) around: Vec<Class>,
    /// The statics this vector replaced, as they were ([`Graph::put_static`]).
    pub(crate) replaced: Vec<(Field, Vec<u8>)>,
}

impl Ents for Graph<'_> {
    /// A node, else a stand-in of `want` carrying that net id (an entity past the probe's graph bound).
    fn ent(&self, id: u64, want: Class) -> Option<P> {
        if let Some(o) = self.by_id.borrow().get(&id) {
            return Some(*o);
        }
        let o = self.make(crate::standins::class(self.m, want, self.fill, &self.around), Some(id)).ok()?;
        crate::standins::fill(self.m, o, self.fill);
        self.stood.set(true);
        Some(o)
    }
    fn base_networkable(&self) -> Option<Class> {
        self.base_networkable
    }
    fn item_def(&self, itemid: i64) -> Option<P> {
        self.defs.get(&itemid).copied()
    }
    fn by_uid(&self, ty: &str, uid: u64) -> Option<P> {
        self.by_uid.get(&(ty.to_owned(), uid)).copied()
    }
}

/// How [`Graph::set`]'s error for a getter-only property ends.
pub(crate) const NO_SETTER: &str = ": no setter";

pub(crate) enum Member {
    Field(Loc),
    Prop(P, Option<P>),
}

impl<'m> Graph<'m> {
    pub fn new(m: &'m Mono) -> Self {
        crate::engine::reset(m);
        Graph {
            m,
            by_id: RefCell::new(HashMap::new()),
            anon: None,
            base_networkable: m.find_class("BaseNetworkable"),
            arena: Vec::new(),
            defs: HashMap::new(),
            by_uid: HashMap::new(),
            stood: Cell::new(false),
            stand_ins: Vec::new(),
            fill: 0,
            around: Vec::new(),
            replaced: Vec::new(),
        }
    }

    /// Files a stand-in made since the last call under the `owner` (`Type.`, `static `, `arg `) and path written since.
    pub fn file_stand_in(&mut self, owner: &str, path: &str) {
        if self.stood.take() {
            self.stand_ins.push((format!("{owner}{path}"), path.to_owned()));
        }
    }

    pub fn node(&self, id: u64) -> Option<P> {
        self.by_id.borrow().get(&id).copied()
    }

    /// An instance of `ty` for node `id` (None: the id-less `this`).
    pub fn spawn(&mut self, ty: &str, id: Option<u64>) -> Result<P, String> {
        let k = self.m.find_class(ty).ok_or_else(|| format!("no class {ty}"))?;
        let o = self.make(k, id)?;
        // the first id-less node is `this`; later ones (by-value items) don't replace it
        if id.is_none() && self.anon.is_none() {
            self.anon = Some(o);
        }
        Ok(o)
    }

    /// A part node (`at` on `host`: a component such as BasePlayer.metabolism) as a `ty` stored in
    /// that field. Its null fields `host` fits are set to `host`: the back-reference vanilla's own
    /// init sets (`BaseMetabolism.owner`), which a probe's `pre` doesn't carry.
    pub fn spawn_part(&mut self, host: P, at: &str, ty: &str) -> Result<P, String> {
        let m = self.m;
        let k = m.find_class(ty).ok_or_else(|| format!("no class {ty}"))?;
        let hk = m.class_of(host);
        let f = m.field(hk, at).ok_or_else(|| format!("{} has no field {at}", m.class_name(hk)))?;
        let o = self.make(k, None)?;
        m.store_ref(host, field_addr(host, f.offset), o);
        for (_, bf) in m.fields(k) {
            if let Kind::Ref(bk) = m.kind(bf.ty)
                && m.is_subclass(hk, bk)
                && (Loc { owner: o, addr: field_addr(o, bf.offset), ty: bf.ty }).read_ptr().is_null()
            {
                m.store_ref(o, field_addr(o, bf.offset), host);
            }
        }
        Ok(o)
    }

    /// A `k`: ctor run where it doesn't throw, native-alive, and with `id`, a `net` carrying it.
    fn make(&self, k: Class, id: Option<u64>) -> Result<P, String> {
        let m = self.m;
        let o = m.instance(k, true).or_else(|_| m.instance(k, false))?;
        crate::engine::adopt(m, o);
        let Some(id) = id else { return Ok(o) };
        let net_k = m.find_class("Network.Networkable").ok_or("no Network.Networkable")?;
        let net = m.instance(net_k, false)?;
        let idf = m.field(net_k, "ID").ok_or("no Networkable.ID")?;
        decode(m, self, Loc { owner: net, addr: field_addr(net, idf.offset), ty: idf.ty }, &Value::from(id))?;
        let nf = m.field(k, "net").ok_or_else(|| format!("{} has no net", m.class_name(k)))?;
        m.store_ref(o, field_addr(o, nf.offset), net);
        self.by_id.borrow_mut().insert(id, o);
        Ok(o)
    }

    pub(crate) fn is_entity_class(&self, k: Class) -> bool {
        self.base_networkable.is_some_and(|b| self.m.is_subclass(k, b) || self.m.is_subclass(b, k))
    }

    pub(crate) fn temp(&mut self, bytes: usize) -> *mut u8 {
        self.arena.push(vec![0u64; bytes.div_ceil(8).max(1)].into_boxed_slice());
        self.arena.last_mut().map_or(std::ptr::null_mut(), |b| b.as_mut_ptr().cast())
    }

    /// Writes `v` at `path` under `o`. Err: the path can't be built here (reported as unmodelled).
    pub fn set(&mut self, o: P, path: &str, v: &Value) -> Result<(), String> {
        let segs: Vec<&str> = path.split('.').collect();
        self.set_at(Cur::Obj(o), &segs, v)
    }

    pub(crate) fn set_at(&mut self, cur: Cur, segs: &[&str], v: &Value) -> Result<(), String> {
        let m = self.m;
        let (seg, rest) = (segs[0], &segs[1..]);
        if seg == "*" {
            let Cur::Slot(at) = cur else { return Err("`*` on a bare object".into()) };
            let Some(vals) = v.as_array() else { return if v.is_null() { Ok(()) } else { Err(format!("`*` wants an array, got {v}")) } };
            let slots = self.ensure_items(at, vals.len())?;
            for (s, x) in slots.into_iter().zip(vals) {
                if rest.is_empty() { self.write(s, x)? } else { self.set_at(Cur::Slot(s), rest, x)? }
            }
            return Ok(());
        }
        let Some(obj_or_struct) = self.target(cur) else { return if v.is_null() { Ok(()) } else { Err(format!("null before .{seg}")) } };
        if rest.is_empty() && seg == "uid" && self.is_class(obj_or_struct, "EntityRef") {
            return self.set_entity_ref(obj_or_struct, v);
        }
        match self.member(obj_or_struct, seg) {
            Some(Member::Field(at)) if rest.is_empty() => self.write(at, v),
            Some(Member::Field(at)) => {
                if let Kind::Ref(k) = m.kind(at.ty)
                    && at.read_ptr().is_null()
                    && rest[0] != "*"
                {
                    if v.is_null() {
                        return Ok(());
                    }
                    let def = (rest == ["itemid"]).then(|| v.as_i64().and_then(|id| self.defs.get(&id).copied())).flatten();
                    let o = match def {
                        Some(d) if m.find_class("ItemDefinition").is_some_and(|dk| m.is_subclass(dk, k)) => d,
                        _ => self.absent(k, rest[0])?,
                    };
                    m.store_ref(at.owner, at.addr, o);
                }
                self.set_at(Cur::Slot(at), rest, v)?;
                if seg == "entityRef" && rest == ["uid"] {
                    self.link_io_ref(obj_or_struct, v);
                }
                Ok(())
            }
            Some(Member::Prop(get, set)) if rest.is_empty() => {
                let set = set.ok_or_else(|| format!("{seg}{NO_SETTER}"))?;
                let ty = m.return_type(get);
                let buf = self.temp(m.type_size(ty).max(8));
                let at = Loc { owner: std::ptr::null_mut(), addr: buf, ty };
                decode(m, self, at, v)?;
                let arg = if matches!(m.kind(ty), Kind::Ref(_) | Kind::Str) { at.read_ptr() } else { buf.cast() };
                m.invoke(set, this_ptr(obj_or_struct), &mut [arg]).map(|_| ())
            }
            Some(Member::Prop(get, _)) => match self.get_prop(obj_or_struct, get).map(|c| self.target(c))? {
                Some(Cur::Obj(o)) => self.set_at(Cur::Obj(o), rest, v),
                _ if v.is_null() => Ok(()),
                _ => {
                    let o = self.fill_backing(obj_or_struct, seg, rest[0])?;
                    self.set_at(Cur::Obj(o), rest, v)
                }
            },
            None if v.is_null() => Ok(()),
            None => Err(format!("no member {seg}")),
        }
    }

    /// `EntityRef.uid`: the cached entity and id, as `EntityRef.Set` leaves them (no serverEntities here).
    fn set_entity_ref(&mut self, er: Cur, v: &Value) -> Result<(), String> {
        let Cur::Slot(at) = er else { return Err("EntityRef not in place".into()) };
        let m = self.m;
        let id = at.sub(m, "id_cached").ok_or("EntityRef.id_cached")?;
        decode(m, self, id, v).or_else(|_| decode(m, self, id, &Value::from(0)))?;
        let ent = at.sub(m, "ent_cached").ok_or("EntityRef.ent_cached")?;
        let target = v.as_u64().and_then(|i| self.node(i)).unwrap_or(std::ptr::null_mut());
        m.store_ref(ent.owner, ent.addr, target);
        Ok(())
    }

    /// An `IORef`'s `ioEnt` (and its entityRef's cache) follow its `entityRef` (IORef.Init's
    /// result); an IOEntity past the graph gets a stand-in.
    fn link_io_ref(&mut self, owner: Cur, v: &Value) {
        let m = self.m;
        let Some(Member::Field(at)) = self.member(owner, "ioEnt") else { return };
        let Kind::Ref(k) = m.kind(at.ty) else { return };
        let target = v.as_u64().filter(|&i| i != 0).and_then(|i| self.ent(i, k)).filter(|&o| m.isinst(o, k).is_some());
        let target = target.unwrap_or(std::ptr::null_mut());
        m.store_ref(at.owner, at.addr, target);
        if let Some(Member::Field(er)) = self.member(owner, "entityRef")
            && let Some(ent) = er.sub(m, "ent_cached")
        {
            m.store_ref(ent.owner, ent.addr, target);
        }
    }

    /// `path`'s value under `o`, in the probe's encoding (null where it doesn't resolve).
    pub fn get(&mut self, o: P, path: &str) -> Value {
        let segs: Vec<&str> = path.split('.').collect();
        self.get_at(Cur::Obj(o), &segs)
    }

    pub(crate) fn get_at(&mut self, cur: Cur, segs: &[&str]) -> Value {
        let m = self.m;
        let Some(cur) = self.target(cur) else { return Value::Null };
        let Some((&seg, rest)) = segs.split_first() else {
            return match cur {
                Cur::Obj(o) => encode_obj(m, self, o),
                Cur::Slot(at) => encode(m, self, at),
            };
        };
        if seg == "*" {
            let Cur::Obj(o) = cur else { return Value::Null };
            let Some(locs) = items(m, o) else { return Value::Null };
            return Value::Array(locs.into_iter().map(|l| self.get_at(Cur::Slot(l), rest)).collect());
        }
        let next = match self.member(cur, seg) {
            Some(Member::Field(at)) => Cur::Slot(at),
            Some(Member::Prop(get, _)) => match self.get_prop(cur, get) {
                Ok(c) => c,
                Err(_) => return Value::Null,
            },
            None => return Value::Null,
        };
        self.get_at(next, rest)
    }

    /// The struct `path` ends on when its encoding is null but it isn't zeroed (an EntityRef still holding an entity).
    pub fn hidden(&mut self, o: P, path: &str) -> Option<String> {
        let m = self.m;
        let mut cur = Cur::Obj(o);
        for seg in path.split('.') {
            let at = self.target(cur)?;
            cur = match self.member(at, seg)? {
                Member::Field(at) => Cur::Slot(at),
                Member::Prop(get, _) => self.get_prop(at, get).ok()?,
            };
        }
        let Cur::Slot(at) = cur else { return None };
        let Kind::Struct(k) = m.kind(at.ty) else { return None };
        // SAFETY: at addresses a value of at.ty.
        let bytes = unsafe { std::slice::from_raw_parts(at.addr, m.type_size(at.ty)) };
        (encode(m, self, at).is_null() && bytes.iter().any(|b| *b != 0)).then(|| m.class_name(k))
    }

    /// Every recorded path of `node` read back.
    pub fn read_node(&mut self, o: P, paths: &Map<String, Value>) -> Map<String, Value> {
        paths.keys().map(|k| (k.clone(), self.get(o, k))).collect()
    }

    /// A reference slot followed to its object (None when null); other slots stay in place.
    fn target(&self, cur: Cur) -> Option<Cur> {
        match cur {
            Cur::Obj(o) => (!o.is_null()).then_some(cur),
            Cur::Slot(at) => match self.m.kind(at.ty) {
                Kind::Ref(_) => {
                    let o = at.read_ptr();
                    (!o.is_null()).then_some(Cur::Obj(o))
                }
                _ => Some(cur),
            },
        }
    }

    fn class_at(&self, cur: Cur) -> Option<Class> {
        match cur {
            Cur::Obj(o) => Some(self.m.class_of(o)),
            Cur::Slot(at) => match self.m.kind(at.ty) {
                Kind::Struct(k) => Some(k),
                _ => None,
            },
        }
    }

    fn is_class(&self, cur: Cur, name: &str) -> bool {
        self.class_at(cur).is_some_and(|k| self.m.class_name(k) == name)
    }

    pub(crate) fn member(&self, cur: Cur, name: &str) -> Option<Member> {
        let m = self.m;
        let k = self.class_at(cur)?;
        if let Some(f) = m.field(k, name).filter(|f| !f.is_static) {
            return Some(Member::Field(match cur {
                Cur::Obj(o) => Loc { owner: o, addr: field_addr(o, f.offset), ty: f.ty },
                Cur::Slot(at) => at.sub(m, name)?,
            }));
        }
        if let Some(method) = name.strip_suffix("()") {
            return m.method_named(k, method, 0).map(|get| Member::Prop(get, None));
        }
        let get = m.accessor(k, name, false)?;
        Some(Member::Prop(get, m.accessor(k, name, true)))
    }

    /// The value of getter `get` on `cur` (a null object: a static one).
    pub(crate) fn get_prop(&mut self, cur: Cur, get: P) -> Result<Cur, String> {
        let m = self.m;
        let ty = m.return_type(get);
        let out = m.invoke(get, this_ptr(cur), &mut [])?;
        Ok(match m.kind(ty) {
            Kind::Ref(_) | Kind::Str => {
                let buf = self.temp(8);
                // SAFETY: an 8-byte buffer this graph owns.
                unsafe { *(buf as *mut P) = out };
                Cur::Slot(Loc { owner: std::ptr::null_mut(), addr: buf, ty })
            }
            _ if out.is_null() => return Err("void getter".into()),
            _ => Cur::Slot(Loc { owner: out, addr: m.unbox(out), ty }),
        })
    }
}

pub(crate) fn field_addr(o: P, offset: usize) -> *mut u8 {
    // SAFETY: offset is an instance field's offset within o.
    unsafe { o.cast::<u8>().add(offset) }
}

fn this_ptr(cur: Cur) -> P {
    match cur {
        Cur::Obj(o) => o,
        Cur::Slot(at) => at.addr.cast(),
    }
}
