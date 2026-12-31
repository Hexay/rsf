//! Statics vectors carry that ours holds as constants, and the ones the harness leaves out:
//! `data/vector-probes/server/exclude.txt`'s bare `Type::field` globs, which also cover vectors
//! captured before an exclude was added.

use std::path::Path;

use bevy_ecs::prelude::World;
use rsf_vectors::Vector;
use rsf_vectors::format::f32_of;
use serde_json::Value;

use crate::clocks::pins::ClockPins;
use crate::gather::pins::SpawnPins;
use crate::probe::{V, inventory};
use crate::watch::Static;

/// The exclude file's globs, `state:` prefixes dropped (for the harness both mean "not compared").
#[derive(Debug, Default)]
pub struct Excludes(pub Vec<String>);

impl Excludes {
    pub fn load(root: &Path) -> Self {
        let text = std::fs::read_to_string(root.join("data/vector-probes/server/exclude.txt")).unwrap_or_default();
        let globs = text
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .map(|l| l.strip_prefix("state:").unwrap_or(l).trim())
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        Self(globs)
    }

    /// Static `Ns.Type.field` against the globs' `Ns.Type::field`.
    pub fn static_excluded(&self, path: &str) -> bool {
        let Some((ty, field)) = path.rsplit_once('.') else { return false };
        let key = format!("{ty}::{field}");
        self.0.iter().any(|g| glob(g, &key))
    }

    /// A node's field key: by field name alone (a node is the concrete type, not the declaring
    /// one), so only globs naming one type and a field count; `EntityRef*::*` or a static
    /// class's `Profiler::*` would cover every field.
    pub fn field_excluded(&self, key: &str) -> bool {
        self.0
            .iter()
            .filter_map(|g| g.split_once("::"))
            .any(|(ty, f)| !ty.contains('*') && !f.trim_matches('*').is_empty() && glob(f, key))
    }
}

/// (fn, entity field, guard): the fn never reads the field in vanilla, by its body and its rsre packet's closure, or
/// reads it only past a guard: a field of `this` that must be recorded false.
const UNREAD_REFS: &[(&str, &str, Option<&str>)] = &[
    ("Rust.Ai.Gen2.State_Dead.OnStateEnter", "lastAttacker", None),
    ("Rust.Ai.Gen2.State_Dead.OnStateEnter", "lastDealtDamageTo", None),
    ("ModularCar.Save", "childVehicles", None),
    // IsEditableNow → CouldBeEdited → AnyNPCMounted
    ("ModularCar.Save", "<AttachedModuleEntities>k__BackingField", Some("inEditableLocation")),
];

/// Whether `v` can run without `key`'s entity or list of entities: its fn reads no such field ([`UNREAD_REFS`]) and
/// `v` has no node to build one from. A recorded one is set and compared as any field.
pub fn unread_ref(v: &Vector, key: &str, val: &Value) -> bool {
    let unrecorded = |id: &Value| id.as_u64().is_some_and(|id| v.pre.node(id).is_none());
    let is_false = |g: &str| v.ent.and_then(|id| v.pre.node(id)).and_then(|n| n.v.get(g)) == Some(&Value::Bool(false));
    UNREAD_REFS.iter().any(|&(f, k, guard)| f == v.f && k == key && guard.is_none_or(is_false))
        && val.as_array().map_or_else(|| unrecorded(val), |ids| ids.iter().all(unrecorded))
}

/// `*` matches any run of characters.
pub fn glob(pat: &str, s: &str) -> bool {
    match pat.split_once('*') {
        None => pat == s,
        Some((head, tail)) => {
            let Some(rest) = s.strip_prefix(head) else { return false };
            (0..=rest.len()).filter(|&i| rest.is_char_boundary(i)).any(|i| glob(tail, &rest[i..]))
        }
    }
}

inventory::submit! {
    // ours runs no game mode (vanilla's default)
    Static { path: "BaseGameMode.svActiveGameMode", read: |_| V::Null, set: None }
}

inventory::submit! {
    // ours places no dynamic dungeons (Halloween/Christmas events): the start value
    Static { path: "DynamicDungeon.nextDungeonPos", read: |_| V::Floats(vec![0.0; 3]), set: None }
}

inventory::submit! {
    // ours has no eras: `Era.None` (LootContainer.FillLoot's filter)
    Static { path: "ConVar.Server.<Era>k__BackingField", read: |_| V::Int(0), set: None }
}

inventory::submit! {
    // `Network.Server.TakeUID`'s counter: a vector that makes items or entities takes vanilla's next
    Static {
        path: "Network.Net.sv.lastValueGiven",
        read: |w| V::Int(w.resource::<crate::entity::NetIds>().last() as i64),
        set: Some(|w, v| {
            let last = v.as_u64().ok_or("not a uid")?;
            let mut ids = w.resource_mut::<crate::entity::NetIds>();
            if last > ids.last() {
                ids.take_next_as(last + 1);
            } else {
                ids.rewind(last);
            }
            Ok(())
        }),
    }
}

inventory::submit! {
    Static { path: "ApartmentRoom.Flag_IsRented", read: |_| V::Int(crate::base::flags::RESERVED1.into()), set: None }
}

inventory::submit! {
    // a plain static, not a convar: ours has no Unity navmesh path (rsf-ai `agent`)
    Static { path: "ConVar.AI.useUnityNavmesh", read: |_| V::Bool(false), set: None }
}

inventory::submit! {
    Static { path: "RFManager.minFreq", read: |_| V::Int((*crate::deployable::electric::rf::FREQS.start()).into()), set: None }
}

inventory::submit! {
    Static { path: "RFManager.maxFreq", read: |_| V::Int((*crate::deployable::electric::rf::FREQS.end()).into()), set: None }
}

inventory::submit! {
    Static { path: "SeismicSensor.MaxRange", read: |_| V::Int(rsf_io::device::sensors::MAX_RANGE.into()), set: None }
}

inventory::submit! {
    // `vector::scope` restores the bench's
    Static {
        path: "World.<Seed>k__BackingField",
        read: |w| V::Int(w.resource::<crate::world::WorldInfo>().seed.into()),
        set: Some(|w, v| {
            let seed = v.as_u64().and_then(|s| u32::try_from(s).ok()).ok_or_else(|| format!("not a u32: {v}"))?;
            w.get_resource_mut::<crate::world::WorldInfo>().ok_or(super::fields::UNMODELLED)?.seed = seed;
            Ok(())
        }),
    }
}

inventory::submit! {
    Static { path: "World.<Salt>k__BackingField", read: |w| V::Int(crate::deployable::quarry::deposit::salt(w).into()), set: None }
}

inventory::submit! {
    // World.Procedural: no level URL (a custom map's)
    Static {
        path: "World.<Procedural>k__BackingField",
        read: |w| V::Bool(w.get_resource::<crate::config::ServerConfig>().is_none_or(|c| c.level_url.is_empty())),
        set: None,
    }
}

fn set_sea(w: &mut World, v: &Value, slot: fn(&mut ClockPins) -> &mut Option<f32>) -> Result<(), String> {
    let x = f32_of(v).ok_or_else(|| format!("not a float: {v}"))?;
    *slot(&mut w.get_resource_or_insert_with(SpawnPins::default).clocks) = Some(x);
    Ok(())
}

fn sea(w: &World, slot: fn(&ClockPins) -> Option<f32>) -> V {
    w.get_resource::<SpawnPins>().and_then(|p| slot(&p.clocks)).map_or(V::Null, V::F32)
}

inventory::submit! {
    Static { path: "WaterSystem.<WaveTime>k__BackingField", read: |w| sea(w, |c| c.wave_time), set: Some(|w, v| set_sea(w, v, |c| &mut c.wave_time)) }
}

inventory::submit! {
    Static {
        path: "Climate.Instance.WeatherState.OceanScale",
        read: |w| sea(w, |c| c.ocean_scale),
        set: Some(|w, v| set_sea(w, v, |c| &mut c.ocean_scale)),
    }
}

inventory::submit! {
    Static { path: "WaterSystem.oceanLevel", read: |_| V::F32(rsf_physics::water::OCEAN_LEVEL), set: None }
}

inventory::submit! {
    Static { path: "AnimatedBuildingBlock.Open", read: |_| V::Int(crate::animal::brain::env::anim_hash("open").into()), set: None }
}

inventory::submit! {
    Static {
        path: "StringPool.closest",
        read: |w| V::Int(w.resource::<crate::truth::StringPool>().get("closest").into()),
        set: None,
    }
}
