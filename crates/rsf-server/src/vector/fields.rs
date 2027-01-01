//! A vector's non-saved `state` paths and statics on ours: the `watch::Field`/`watch::Static`
//! registry (vanilla names), plus convars by name. A path with a setter is written; one with only a
//! reader, or a prefab constant (`emit::fields::constants`), must already hold vanilla's value, else
//! the vector skips; anything ours doesn't model on that entity is `UNMODELLED`: the run goes on and
//! a fail names it.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, OnceLock};

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use crate::probe::{V, inventory};
use crate::watch::{Field, Static};

/// Null is a state of its own here, handed to the setter: a car that has found no track yet, or has no `completeTrain`.
pub const NULLABLE: &[&str] = &["_frontTrackSection.dataIndex", "RearTrackSection.dataIndex", "completeTrain.LinedUpToUnload"];

/// Node keys the build itself answers (spawn from prefab and pose).
pub const SPAWN_KEYS: &[&str] = &["prefabID", "transform.position", "transform.rotation", "IsDestroyed", "children"];

fn registrations(path: &str) -> &'static [&'static Field] {
    static MAP: OnceLock<HashMap<&'static str, Vec<&'static Field>>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut m: HashMap<&'static str, Vec<&'static Field>> = HashMap::new();
        inventory::iter::<Field>().for_each(|f| m.entry(f.path).or_default().push(f));
        m
    });
    map.get(path).map_or(&[], Vec::as_slice)
}

/// `path on Type` for every lookup two registrations answered (see [`field`]); tests/vectors.rs fails on any.
static COLLISIONS: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub fn collisions() -> Vec<String> {
    COLLISIONS.lock().map(|c| c.iter().cloned().collect()).unwrap_or_default()
}

/// The registration of `path` that reads `e`; several types may name a field alike, and one that
/// reads none of them models it for another type only: `e`'s is unmodelled, as an unregistered one.
/// Two that both read `e` would be picked by link order (`inventory`), which differs between builds:
/// an error, recorded in [`COLLISIONS`].
pub(crate) fn field(world: &World, e: Entity, path: &str) -> Result<Option<&'static Field>, String> {
    let reads = |f: &Field| (f.read)(world, e).is_some();
    let mut hits = registrations(path).iter().copied().filter(|f| reads(f));
    match (hits.next(), hits.next()) {
        (Some(_), Some(_)) => {
            let ty = crate::deployable::ctx::prefab(world, e).map_or("?", |p| p.type_name.as_str());
            let what = format!("{path} on {ty}");
            if let Ok(mut c) = COLLISIONS.lock() {
                c.insert(what.clone());
            }
            Err(format!("ambiguous: 2+ registrations read {what}"))
        }
        (one, _) => Ok(one.or_else(|| POSE.iter().find(|f| f.path == path && reads(f)))),
    }
}

/// Any entity's pose, below the type-specific registrations (a car's). Position is set because a
/// mid-ServerInit pre (a swimming animal) holds an unclamped point its restore moved; scale isn't saved.
/// Rotation: a root's kept quaternion (`set_ServerRotation`; one ours holds only as Euler stays
/// unmodelled), a `SetParent` child's world rotation (template/slot children aren't in Unity's frame).
static POSE: [Field; 4] = [
    Field {
        path: "transform.rotation",
        read: |w, e| {
            let euler = w.get::<crate::entity::Transform>(e)?.rotation;
            let held = w.get::<crate::entity::bounds::StoredRotation>(e).filter(|s| s.euler == euler)?;
            crate::children::parent_of(w, e).is_none().then(|| V::from(held.q))
        },
        set: None,
    },
    Field {
        path: "transform.rotation",
        read: |w, e| crate::children::parenting::world_pose(w, e).map(|(_, q)| V::from(q)),
        set: None,
    },
    Field {
        path: "transform.position",
        read: |w, e| {
            // an owned `Held`'s Transform is local to the hand (vanilla's save has no pos), the recorded key is the world one
            let held = w.get::<crate::entity::held::Held>(e).is_some_and(|h| h.owner.is_some());
            // nor is a child's pose whose parent no node carries: its save's is parent-local
            let orphan = w.get::<crate::entity::saved::Restored>(e).is_some_and(|r| r.0.parent.as_deref().is_some_and(|p| p.uid.0 != 0));
            let root = !held && !orphan && crate::children::parent_of(w, e).is_none();
            w.get::<crate::entity::Transform>(e).filter(|_| root).map(|t| V::from(t.position))
        },
        set: Some(|w, e, v| {
            let p = <rsf_physics::Vec3 as super::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            w.get_mut::<crate::entity::Transform>(e).ok_or("no Transform")?.position = p.into();
            crate::entity::colliders::move_colliders(w, e);
            Ok(())
        }),
    },
    Field {
        path: "transform.localScale",
        read: |w, e| w.get::<crate::entity::Transform>(e).map(|_| V::from(crate::entity::bounds::scale_of(w, e))),
        set: Some(|w, e, v| {
            let s = <rsf_physics::Vec3 as super::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            w.entity_mut(e).insert(crate::entity::bounds::EntityScale(s));
            Ok(())
        }),
    },
];

fn static_(path: &str) -> Option<&'static Static> {
    static MAP: OnceLock<HashMap<&'static str, &'static Static>> = OnceLock::new();
    MAP.get_or_init(|| inventory::iter::<Static>().map(|s| (s.path, s)).collect()).get(path).copied()
}

/// Whether ours models `path` on `e` with a setter.
pub fn settable(world: &World, e: Entity, path: &str) -> bool {
    field(world, e, path).ok().flatten().is_some_and(|f| f.set.is_some() && (f.read)(world, e).is_some())
}

/// A registration's value, else the prefab constant, else the saved value (`emit::fields`).
pub fn read_v(world: &World, e: Entity, path: &str) -> Option<V> {
    field(world, e, path)
        .ok()?
        .and_then(|f| (f.read)(world, e))
        .or_else(|| crate::emit::fields::constants::read(world, e, path))
        .or_else(|| crate::emit::fields::saved::read(world, e, path))
}

pub fn read(world: &World, e: Entity, path: &str) -> Option<Value> {
    read_v(world, e, path).map(|v| v.json())
}

/// Some type registers `path` (it may not read on a given entity: `read` is None there).
pub fn registered(path: &str) -> bool {
    !registrations(path).is_empty()
}

pub fn read_static(world: &World, path: &str) -> Option<Value> {
    static_(path).map(|s| (s.read)(world).json())
}

/// The convar backed by C# field `path`; a property convar's backing field
/// (`ConVar.Time._missiontimerscale`) has the property as source.
fn convar_of<'v>(vars: &'v crate::conn::convars::ConsoleVars, path: &str) -> Option<&'v str> {
    let property = path.rsplit_once("._").map(|(ty, f)| format!("{ty}.{f}"));
    vars.name_of_source(path).or_else(|| vars.name_of_source(property.as_deref()?))
}

/// [`read_static`], else the convar backed by that C# field.
pub fn read_static_or_convar(world: &World, path: &str) -> Option<Value> {
    read_static(world, path).or_else(|| {
        let vars = world.get_resource::<crate::conn::convars::ConsoleVars>()?;
        vars.json(convar_of(vars, path)?)
    })
}

fn held(got: Value, want: &Value) -> Result<(), String> {
    if &got == want { Ok(()) } else { Err(format!("not settable (ours {got}, vanilla {want})")) }
}

/// [`set`]'s and [`set_static`]'s error for a field ours has no reader or setter for (it isn't
/// modelled), as opposed to a modelled one holding another value.
pub const UNMODELLED: &str = "not settable";

/// A field no registration reads on `e`: its prefab constant must hold vanilla's value; else a
/// saved one goes through ours' save and the type's Load (`emit::fields::saved::write`); else it
/// may be one whose setter makes its state (the first setter that takes it), else unmodelled.
pub fn set(world: &mut World, e: Entity, path: &str, val: &Value) -> Result<(), String> {
    let Some(f) = field(world, e, path)? else {
        if let Some(c) = crate::emit::fields::constants::read(world, e, path) {
            return held(c.json(), val);
        }
        if let Some(r) = crate::emit::fields::saved::write(world, e, path, val) {
            return r;
        }
        return registrations(path).iter().filter_map(|f| f.set).find_map(|set| set(world, e, val).ok()).ok_or_else(|| UNMODELLED.into());
    };
    match f.set {
        Some(set) => set(world, e, val),
        None => held((f.read)(world, e).unwrap_or(V::Null).json(), val),
    }
}

/// A registered static, else the convar backed by that C# field (convars.json `source`); the
/// convar's bench value goes to `undo`.
pub fn set_static(world: &mut World, path: &str, val: &Value, undo: &mut Vec<(String, String)>) -> Result<(), String> {
    if let Some(s) = static_(path) {
        return match s.set {
            Some(set) => set(world, val),
            None => held((s.read)(world).json(), val),
        };
    }
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>().ok_or("no convars")?;
    let name = convar_of(vars, path).ok_or(UNMODELLED)?.to_owned();
    let text = match val {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => match rsf_vectors::format::f32_of(val) {
            Some(f) => f.to_string(),
            None => s.clone(),
        },
        v => return Err(format!("convar value {v}")),
    };
    let old = crate::conn::convars::get_or_set(world, &name, None).ok_or_else(|| format!("convar {name} not in ours"))?;
    crate::conn::convars::get_or_set(world, &name, Some(&text));
    undo.push((name, old));
    Ok(())
}

inventory::submit! {
    Field {
        path: "_health",
        read: |w, e| w.get::<crate::combat::hurt::Combat>(e).map(|c| V::F32(c.health)),
        set: Some(|w, e, v| {
            let h = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
            w.get::<crate::combat::hurt::Combat>(e).ok_or("no Combat")?;
            crate::combat::hurt::set_health(w, e, h);
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "lifestate",
        read: |w, e| w.get::<crate::combat::hurt::Combat>(e).map(|c| V::Int(i64::from(c.dead))),
        set: Some(|w, e, v| {
            let s = v.as_i64().ok_or("not an int")?;
            w.get::<crate::combat::hurt::Combat>(e).ok_or("no Combat")?;
            crate::combat::hurt::set_dead(w, e, s != 0);
            Ok(())
        }),
    }
}

inventory::submit! {
    Field {
        path: "lastAttackedTime",
        read: |w, e| Some(V::F32(w.get::<crate::combat::hurt::LastAttacked>(e).map_or(f32::NEG_INFINITY, |a| a.0))),
        set: Some(|w, e, v| {
            let t = rsf_vectors::format::f32_of(v).ok_or("not a float")?;
            let mut em = w.entity_mut(e);
            if t == f32::NEG_INFINITY {
                em.remove::<crate::combat::hurt::LastAttacked>();
            } else {
                em.insert(crate::combat::hurt::LastAttacked(t));
            }
            Ok(())
        }),
    }
}

/// `IOEntity.IOType` by its enum order.
const IO_TYPES: [&str; 5] = ["Electric", "Fluidic", "Kinetic", "Generic", "Industrial"];

inventory::submit! {
    Field {
        path: "ioType",
        read: |w, e| {
            let ty = crate::deployable::ctx::prefab(w, e)?.io.as_ref()?.get("ioType")?.as_str()?;
            IO_TYPES.iter().position(|t| *t == ty).map(|i| V::Int(i as i64))
        },
        set: None,
    }
}

inventory::submit! {
    Field {
        path: "flags",
        read: |w, e| {
            let flags = w.get::<crate::entity::held::Held>(e).map_or_else(|| crate::base::flags::get(w, e), |h| h.flags);
            Some(V::Int(flags.into()))
        },
        set: Some(|w, e, v| {
            let want = v.as_i64().ok_or("not an int")? as i32;
            // gotcha: `flags::get` never reads `Held.flags`, and a second copy would outlive the call in the save
            if let Some(mut h) = w.get_mut::<crate::entity::held::Held>(e) {
                h.flags = want;
                crate::entity::net_cache::invalidate(w, e);
                return Ok(());
            }
            let have = crate::base::flags::get(w, e);
            for bit in (0..31).map(|b| 1i32 << b).filter(|b| (want ^ have) & b != 0) {
                crate::base::flags::set_local(w, e, bit, want & bit != 0);
            }
            // an opened door's OnFlagsChanged sets Busy; the recorded flags are from before it
            if crate::base::flags::get(w, e) != want {
                crate::entity::flags_port::write_raw(w, e, want);
                crate::entity::net_cache::invalidate(w, e);
            }
            held(V::Int(crate::base::flags::get(w, e).into()).json(), v)
        }),
    }
}
