//! Native-object stubs for vector replay: each spawned UnityEngine.Object gets a fake
//! `m_CachedPtr` (so `obj != null` holds); `GetComponent<T>` answers with the object itself when
//! it is a T; `Component.transform` is a Transform per object, its hierarchy in [`crate::transform`].
//! Unrouted engine calls still throw MissingMethodException.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;

use crate::mono::{Class, Mono, P};
use crate::reflect::HEADER;

#[derive(Default)]
struct Engine {
    /// fake native pointer → its managed object
    objs: HashMap<u64, P>,
    /// (component's fake pointer, Transform or GameObject) → that wrapper's fake pointer
    siblings: HashMap<(u64, &'static str), u64>,
    /// fake native pointer → a GC handle to its managed object
    handles: HashMap<u64, P>,
    next: u64,
}

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::default());
    static MONO: Cell<*const Mono> = const { Cell::new(std::ptr::null()) };
}

/// Forgets the previous replay's objects and hierarchy, and releases their handles and pins.
pub fn reset(m: &Mono) {
    let old = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let next = e.next;
        std::mem::replace(&mut *e, Engine { next, ..Engine::default() })
    });
    for h in old.handles.into_values() {
        // SAFETY: a v2 handle from Mono::handle, freed once.
        unsafe { (m.api.mono_gchandle_free_v2)(h) };
    }
    crate::transform::reset();
    m.unpin_all();
}

/// Gives `o` (a UnityEngine.Object) a fresh fake native pointer and returns it.
pub fn adopt(m: &Mono, o: P) -> Option<u64> {
    let k = m.class_of(o);
    let f = m.field(k, "m_CachedPtr")?;
    // Gotcha: Object.GetInstanceID reads an int at m_CachedPtr + 8 (offset_of_instance_id), so the
    // fake points at real memory holding a unique id.
    let fake = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        e.next += 1;
        let native: &'static mut [u64; 8] = Box::leak(Box::new([0; 8]));
        native[1] = e.next;
        let fake = native.as_ptr() as u64;
        e.objs.insert(fake, o);
        fake
    });
    // SAFETY: m_CachedPtr is an IntPtr instance field of o.
    unsafe { *(o.cast::<u8>().add(f.offset) as *mut u64) = fake };
    Some(fake)
}

/// What a binding returns for the native object at `fake`: a GC handle to its wrapper (null if none).
pub fn handle_of(m: &Mono, fake: u64) -> P {
    if let Some(h) = ENGINE.with(|e| e.borrow().handles.get(&fake).copied()) {
        return h;
    }
    let Some(o) = obj(fake as P) else { return std::ptr::null_mut() };
    let h = m.handle(o);
    ENGINE.with(|e| e.borrow_mut().handles.insert(fake, h));
    h
}

fn obj(fake: P) -> Option<P> {
    ENGINE.with(|e| e.borrow().objs.get(&(fake as u64)).copied())
}

pub fn with_mono<R>(f: impl FnOnce(&Mono) -> R) -> Option<R> {
    let m = MONO.get();
    // SAFETY: set by install() to the Mono that lives for the whole process.
    (!m.is_null()).then(|| f(unsafe { &*m }))
}

extern "C" fn get_component(this: P, ty: P, one_further: P) {
    let hit = with_mono(|m| {
        let o = obj(this)?;
        // SAFETY: a System.RuntimeType: its MonoType* follows the object header.
        let t = unsafe { *(ty.cast::<u8>().add(HEADER) as *const P) };
        m.isinst(o, m.class_of_type(t))
    });
    // SAFETY: CastHelper<T> { T t; IntPtr onePointerFurtherThanT }: the result slot is one pointer back.
    unsafe { *(one_further.cast::<P>().sub(1)) = hit.flatten().unwrap_or(std::ptr::null_mut()) };
}

extern "C" fn get_transform(this: P) -> P {
    with_mono(|m| sibling(m, this, "UnityEngine.Transform")).flatten().unwrap_or(std::ptr::null_mut())
}

extern "C" fn get_game_object(this: P) -> P {
    with_mono(|m| sibling(m, this, "UnityEngine.GameObject")).flatten().unwrap_or(std::ptr::null_mut())
}

/// The GC handle of `this` component's Transform or GameObject (bare wrappers), made on first use.
fn sibling(m: &Mono, this: P, class: &'static str) -> Option<P> {
    if let Some(fake) = ENGINE.with(|e| e.borrow().siblings.get(&(this as u64, class)).copied()) {
        return Some(handle_of(m, fake));
    }
    let t = m.instance(m.find_class(class)?, false).ok()?;
    m.pin(t);
    let fake = adopt(m, t)?;
    ENGINE.with(|e| e.borrow_mut().siblings.insert((this as u64, class), fake));
    Some(handle_of(m, fake))
}

/// `GameObject.GetComponent`: the GameObject wrapper's owner (the one object per GameObject) when it is a T.
extern "C" fn go_get_component(this: P, ty: P, one_further: P) {
    let owner = ENGINE.with(|e| {
        let e = e.borrow();
        e.siblings.iter().find(|((_, c), f)| *c == "UnityEngine.GameObject" && **f == this as u64).map(|((o, _), _)| *o)
    });
    get_component(owner.map_or(std::ptr::null_mut(), |o| o as P), ty, one_further);
}

/// `new ScriptableObject()` / `new GameObject(name)` from managed code: the wrapper becomes a native object.
extern "C" fn create_native(this: P) {
    with_mono(|m| adopt(m, this));
}

extern "C" fn create_game_object(this: P, _name: P) {
    create_native(this);
}

/// `new AnimationCurve(keys)`: a non-null native pointer; evaluating one stays unrouted.
extern "C" fn animation_curve(_keys: P) -> P {
    Box::leak(Box::new([0u64; 8])).as_mut_ptr().cast()
}

extern "C" fn ignore_bool(_this: P, _v: u8) {}

pub fn install(m: &Mono) {
    MONO.set(m);
    let routes: &[(&str, *const c_void)] = &[
        ("UnityEngine.GameObject::GetComponentFastPath_Injected", go_get_component as *const _),
        ("UnityEngine.ScriptableObject::CreateScriptableObject", create_native as *const _),
        ("UnityEngine.GameObject::Internal_CreateGameObject_Injected", create_game_object as *const _),
        ("UnityEngine.AnimationCurve::Internal_Create_Injected", animation_curve as *const _),
        // write-only here: nothing the oracle reads back (get_hasChanged stays unrouted)
        ("UnityEngine.Transform::set_hasChanged_Injected", ignore_bool as *const _),
        ("UnityEngine.Component::GetComponentFastPath_Injected", get_component as *const _),
        ("UnityEngine.Component::get_transform_Injected", get_transform as *const _),
        ("UnityEngine.Component::get_gameObject_Injected", get_game_object as *const _),
    ];
    for (n, f) in routes {
        m.icall(n, *f);
    }
    crate::transform::install(m);
}

impl Mono {
    pub fn isinst(&self, o: P, k: Class) -> Option<P> {
        // SAFETY: o and k are live.
        let r = unsafe { (self.api.mono_object_isinst)(o, k.0) };
        (!r.is_null()).then_some(r)
    }

    /// A strong GC handle to `o`: what Unity's bindings return for a native object's managed
    /// wrapper. Gotcha: managed `GCHandle` holds the v2 (pointer) form, not mono_gchandle_new's u32.
    pub fn handle(&self, o: P) -> P {
        // SAFETY: o is live.
        unsafe { (self.api.mono_gchandle_new_v2)(o, 0) }
    }
}
