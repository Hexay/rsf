//! Native-object stubs for vector replay: each spawned UnityEngine.Object gets a fake
//! `m_CachedPtr` (so `obj != null` holds); `GetComponent<T>` answers with the object itself when
//! it is a T; `Component.transform` is a Transform per object with a position/rotation side table
//! (no parents: local = world). Unrouted engine calls still throw MissingMethodException.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;

use crate::mono::{Class, Mono, P};
use crate::reflect::HEADER;

#[derive(Default)]
struct Engine {
    /// fake native pointer → its managed object
    objs: HashMap<u64, P>,
    /// (component's fake pointer, Transform or GameObject) → that wrapper's GC handle
    siblings: HashMap<(u64, &'static str), P>,
    /// Transform's fake pointer → (position, rotation)
    poses: HashMap<u64, ([f32; 3], [f32; 4])>,
    next: u64,
}

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::default());
    static MONO: Cell<*const Mono> = const { Cell::new(std::ptr::null()) };
}

const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// Forgets the previous vector's objects.
/// Forgets the previous replay's objects and releases their handles and pins.
pub fn reset(m: &Mono) {
    let old = ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        let next = e.next;
        std::mem::replace(&mut *e, Engine { next, ..Engine::default() })
    });
    for h in old.siblings.into_values() {
        // SAFETY: a v2 handle from Mono::handle, freed once.
        unsafe { (m.api.mono_gchandle_free_v2)(h) };
    }
    m.unpin_all();
}

/// Gives `o` (a UnityEngine.Object) a fresh fake native pointer.
pub fn adopt(m: &Mono, o: P) {
    let k = m.class_of(o);
    let Some(f) = m.field(k, "m_CachedPtr") else { return };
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
    if let Some(h) = ENGINE.with(|e| e.borrow().siblings.get(&(this as u64, class)).copied()) {
        return Some(h);
    }
    let t = m.instance(m.find_class(class)?, false).ok()?;
    adopt(m, t);
    let h = m.handle(t);
    ENGINE.with(|e| e.borrow_mut().siblings.insert((this as u64, class), h));
    Some(h)
}

fn pose<R>(this: P, f: impl FnOnce(&mut ([f32; 3], [f32; 4])) -> R) -> R {
    ENGINE.with(|e| f(e.borrow_mut().poses.entry(this as u64).or_insert(([0.0; 3], IDENTITY))))
}

extern "C" fn get_position(this: P, out: *mut [f32; 3]) {
    // SAFETY: out is the managed `out Vector3`.
    pose(this, |p| unsafe { *out = p.0 });
}
extern "C" fn set_position(this: P, v: *const [f32; 3]) {
    // SAFETY: v is the managed `ref Vector3`.
    pose(this, |p| p.0 = unsafe { *v });
}
extern "C" fn get_rotation(this: P, out: *mut [f32; 4]) {
    // SAFETY: out is the managed `out Quaternion`.
    pose(this, |p| unsafe { *out = p.1 });
}
extern "C" fn set_rotation(this: P, v: *const [f32; 4]) {
    // SAFETY: v is the managed `ref Quaternion`.
    pose(this, |p| p.1 = unsafe { *v });
}

pub fn install(m: &Mono) {
    MONO.set(m);
    let routes: &[(&str, *const c_void)] = &[
        ("UnityEngine.Component::GetComponentFastPath_Injected", get_component as *const _),
        ("UnityEngine.Component::get_transform_Injected", get_transform as *const _),
        ("UnityEngine.Component::get_gameObject_Injected", get_game_object as *const _),
        ("UnityEngine.Transform::get_position_Injected", get_position as *const _),
        ("UnityEngine.Transform::set_position_Injected", set_position as *const _),
        ("UnityEngine.Transform::get_localPosition_Injected", get_position as *const _),
        ("UnityEngine.Transform::set_localPosition_Injected", set_position as *const _),
        ("UnityEngine.Transform::get_rotation_Injected", get_rotation as *const _),
        ("UnityEngine.Transform::set_rotation_Injected", set_rotation as *const _),
        ("UnityEngine.Transform::get_localRotation_Injected", get_rotation as *const _),
        ("UnityEngine.Transform::set_localRotation_Injected", set_rotation as *const _),
    ];
    for (n, f) in routes {
        m.icall(n, *f);
    }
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
