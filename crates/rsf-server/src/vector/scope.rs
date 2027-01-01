//! One vector on the bench: build `pre` (saved nodes through `persist::load::spawn_records`,
//! save-less ones from their prefab, then registered setters, statics, clock, Random state),
//! call, observe, and restore the bench whatever happened (a panic is re-raised after).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use base64::Engine as _;
use bevy_ecs::error::FallbackErrorHandler;
use bevy_ecs::prelude::{Entity, World};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;
use rsf_proto::{Limits, Message};
use rsf_vectors::Vector;
use rsf_vectors::check::Observed;
use rsf_vectors::format::Node;
use rsf_vectors::reason;
use serde_json::{Map, Value};

use super::Json;
use super::fields::{self, NULLABLE, SPAWN_KEYS};
use super::statics::{Excludes, unread_ref};
use crate::entity::{NetId, NetIds, NetIndex, Networkable};
use crate::net::Outbox;
use crate::determinism::start::StartFrame;
use crate::rand::shared::Shared;
use crate::sim::{RealTimeSkew, SimTime};
use crate::world::safe_zones::SafeZones;

type Call = fn(&mut World, &Vector) -> Result<Option<Json>, String>;

/// What the bench held before the vector.
struct Before {
    entities: HashSet<Entity>,
    ids: NetIds,
    time: SimTime,
    skew: Option<f32>,
    start: Option<StartFrame>,
    shared: bool,
    /// Lockstep's `InvokeHandler`, which a non-player's `NetworkPositionTick` vector installs.
    handler: bool,
    /// Vanilla statics ours creates lazily (`Contacts`, `Missions`): absent is their state at server start.
    contacts: bool,
    missions: bool,
    /// Per-site streams (`rand::SimStreams`): an unpinned draw must not see an earlier vector's.
    streams: Option<crate::rand::SimStreams>,
    /// Net-id-keyed clock state (livestock `conditions`): a later vector reusing the id must not see it.
    pins: Option<crate::gather::pins::SpawnPins>,
    /// A static by userid, which captures share: a despawned shelter stays in its owner's list.
    shelters: crate::deployable::small::legacy_shelter_port::SheltersPerPlayer,
    /// `playerStateManager`'s cache, by userid too: a state a vector loaded is in its player's later saves.
    states: Option<crate::persist::player_states::PlayerStates>,
    /// Convars the vector set, with their bench values.
    undo: Vec<(String, String)>,
    /// `World.Seed`, which a vector's static sets.
    seed: Option<u32>,
    /// The bench map's safe zones, while a vector of another map runs with that map's.
    zones: Option<SafeZones>,
    parked: Vec<super::park::Parked>,
}

/// What the scope takes from the port besides the vector.
pub struct Cfg<'a> {
    pub excludes: &'a Excludes,
    /// Every fn a vector names or records as a callee.
    pub probed: &'a HashSet<String>,
    /// An input the capture didn't record (`captures`).
    pub missing: Option<String>,
}

pub fn run(world: &mut World, v: &Vector, call: Call, cfg: Cfg) -> Result<Observed, String> {
    let mut before = Before {
        entities: world.query::<Entity>().iter(world).collect(),
        ids: world.resource::<NetIds>().clone(),
        time: *world.resource::<SimTime>(),
        skew: world.get_resource::<RealTimeSkew>().map(|s| s.0),
        start: world.get_resource::<StartFrame>().copied(),
        shared: world.contains_resource::<Shared>(),
        handler: world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>(),
        contacts: world.contains_resource::<crate::notify::contacts::Contacts>(),
        missions: world.contains_resource::<crate::notify::missions::Missions>(),
        streams: world.get_resource::<crate::rand::SimStreams>().cloned(),
        pins: world.get_resource::<crate::gather::pins::SpawnPins>().cloned(),
        shelters: world.resource::<NetIndex>().1.shelters.clone(),
        states: world.get_resource::<crate::persist::Persist>().map(|p| p.states.clone()),
        undo: Vec::new(),
        seed: world.get_resource::<crate::world::WorldInfo>().map(|w| w.seed),
        zones: take_recorded_zones(world, v),
        parked: Vec::new(),
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build_call_observe(world, v, call, &cfg, &mut before)));
    restore(world, before);
    r.unwrap_or_else(|p| super::world_size::no_samples(&*p).map_or_else(|| std::panic::resume_unwind(p), Err))
}

/// Puts the recorded map's safe zones in; the bench's own come back when they were swapped out.
fn take_recorded_zones(world: &mut World, v: &Vector) -> Option<SafeZones> {
    let map = v.map.as_ref()?;
    let bench = world.get_resource::<crate::world::WorldInfo>().map(|w| (w.size, w.seed))?;
    if bench == (map.size, map.seed) {
        return None;
    }
    let old = world.remove_resource::<SafeZones>()?;
    crate::world::safe_zones::load_world(world, map.size, map.seed);
    Some(old)
}

fn build_call_observe(world: &mut World, v: &Vector, call: Call, cfg: &Cfg, before: &mut Before) -> Result<Observed, String> {
    crate::blueprints::vector::fresh_file(world)?;
    // the clock first: loads turn saved relative times (`x - Time.time`) back into absolute ones
    if let (Some(t), Some(f)) = (v.pre.time(), v.pre.frame()) {
        let mut st = world.resource_mut::<SimTime>();
        st.now = Duration::from_secs_f64(f64::from(t));
        st.frame = f as u64;
        if let Some(rt) = v.pre.realtime() {
            world.insert_resource(RealTimeSkew(rt - t));
        }
        // lockstep's Time.time counts frames from its start frame: put that where pre's time is 0
        if let Some(s) = before.start {
            let k = (f64::from(t) / s.dt).round();
            // as-ok: the vector harness's frame arithmetic
            if (k * s.dt - f64::from(t)).abs() < 1e-6 && k as i64 <= f {
                // as-ok: as above
                world.insert_resource(StartFrame { frame: (f - k as i64) as u64, dt: s.dt });
            } else {
                world.remove_resource::<StartFrame>();
            }
        }
    }
    if let Some(dt) = v.pre.delta_time() {
        // det's frames are all alike: its smoothDeltaTime has settled at one
        let mut time = world.resource_mut::<SimTime>();
        (time.delta, time.smooth) = (dt, rsf_unity::time::SmoothDelta::steady(dt));
        // inside FixedUpdate `deltaTime` reads `fixedDeltaTime` and `fixedTime` = `Time.time`
        let fixed = (f64::from(dt) == crate::clocks::fixed::FIXED_DT).then(|| v.pre.time()).flatten();
        crate::clocks::fixed::set_step(world, fixed);
    }
    let last_step = v.pre.fxt.as_ref().and_then(<f32 as super::FromValue>::from_value);
    crate::clocks::fixed::set_last_step(world, last_step);
    crate::entity::position_tick_vector::forget_changed();
    super::park::park(world, v, &mut before.parked);
    let loaded = super::loaded::record(world, v)?;
    build_nodes(world, v, loaded.as_ref())?;
    super::save_arg::connect_viewer(world, v)?;
    super::save_arg::connect_players(world, v)?;
    super::gen2::host(world, v)?;
    let mut unmodelled: Vec<String> = cfg.missing.iter().cloned().chain(super::items::unrecorded(v)).collect();
    crate::persist::boot_cache::start_empty(world);
    unmodelled.extend(loaded.as_ref().and_then(|r| super::loaded::unrecorded(v, r)));
    let loaded = loaded.is_some();
    for n in &v.pre.nodes {
        // a non-entity `this` (a work queue) with nothing recorded: nothing to build
        if n.id.is_none() && n.v.iter().all(|(k, val)| val.is_null() || SPAWN_KEYS.contains(&k.as_str())) {
            continue;
        }
        // a located component's fields are its host's under the member path; a plain-class `this`
        // (no host) is by value: the invoker decodes it
        let (e, at) = match (n.id, n.part()) {
            (Some(id), _) => (entity(world, id), None),
            (None, Some((host, at))) => (entity(world, host), Some(at)),
            (None, None) if n.host.is_some() => return Err(format!("component {} not located from its host", n.ty)),
            (None, None) => continue,
        };
        let e = e.ok_or_else(|| format!("node {} not built", n.ty))?;
        let mut unset = Vec::new();
        let path_of = |k: &String| at.map_or_else(|| k.clone(), |at| format!("{at}.{k}"));
        // a held key (reader only) may derive from settable ones (rigidBody.GetAccumulatedForce()): check
        // it after; `flags` first, as its OnFlagsChanged writes other recorded fields (a door's animator)
        let mut keys: Vec<_> = n.v.iter().collect();
        // a loaded `this` has its record's state; only the instance's own stamp is pre's
        keys.retain(|(k, _)| !loaded || n.id != v.ent || k.as_str() == "creationFrame");
        keys.sort_by_cached_key(|(k, _)| (!fields::settable(world, e, &path_of(k)), k.as_str() != "flags"));
        for (k, val) in keys {
            let path = path_of(k);
            // the build answers a pose key unless ours models it with a setter (the heli's rotation)
            let spawned = SPAWN_KEYS.contains(&k.as_str()) && !fields::settable(world, e, &path);
            if (!val.is_null() || NULLABLE.contains(&k.as_str())) && !spawned && !cfg.excludes.field_excluded(k) && !unread_ref(v, k, val)
                && let Err(why) = super::gen2::set_field(world, e, n, at.is_some(), k, &path, val)
            {
                let at = if why == fields::UNMODELLED { &mut unmodelled } else { &mut unset };
                at.push(format!("pre {}.{k}: {why}", n.ty));
            }
        }
        // the skip names the first; RSF_VECTORS_UNSET lists every path a node lacks a setter for
        // and every path whose setter doesn't read back what it was given
        if std::env::var_os("RSF_VECTORS_UNSET").is_some() {
            if unset.len() > 1 {
                eprintln!("{}: {}", v.src, unset.join("; "));
            }
            for (k, val) in n.v.iter().filter(|(_, val)| !val.is_null()) {
                let path = path_of(k);
                if fields::settable(world, e, &path) && let Some(got) = fields::read(world, e, &path).filter(|got| got != val) {
                    eprintln!("readback {} {}.{k}: set {val} reads {got}", v.src, n.ty);
                }
            }
        }
        if let Some(first) = unset.into_iter().next() {
            return Err(first);
        }
    }
    for (k, val) in v.pre.s.iter().filter(|(k, _)| !cfg.excludes.static_excluded(k)) {
        match fields::set_static(world, k, val, &mut before.undo) {
            Err(why) if why == fields::UNMODELLED => unmodelled.push(format!("pre static {k}: {why}")),
            r => r.map_err(|why| format!("pre static {k}: {why}"))?,
        }
    }
    if let Some(s) = v.pre.rng {
        world.insert_resource(Shared::at_state(s.map(|w| w as u32)));
    }
    if let Some(dir) = std::env::var_os("RSF_VECTORS_RANDLOG") {
        let p = std::path::Path::new(&dir).join(format!("{}.jsonl", v.src.replace('#', "_")));
        crate::rand::log::install(world, Some(&p), 6);
    }
    crate::vehicle::car_sync::mark_all_synced(world);
    let tracer = super::callees::install(world, cfg.probed)?;
    super::save_arg::take_msg();
    super::save_arg::take_chain_msg();
    super::items::take_this();
    super::answers::clear();
    rsf_vectors::step::restart();
    super::born::start(world, v);
    let ret = {
        let _scope = crate::probe::scope(world);
        let _host = crate::probe::host_scope(v.ent);
        // a state the unmodelled fields would have ruled out may panic the port: Observed::panicked
        match (std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| call(world, v))), unmodelled.is_empty()) {
            (Ok(r), _) => r?,
            (Err(p), false) if super::world_size::no_samples(&*p).is_some() => std::panic::resume_unwind(p),
            (Err(_), false) => return Ok(Observed { unmodelled, panicked: true, ..Default::default() }),
            (Err(p), true) => std::panic::resume_unwind(p),
        }
    };
    crate::rand::log::flush(world);
    world.remove_resource::<crate::rand::log::RandLog>();
    let calls = tracer.calls(world);
    let brains = super::gen2::observe(world, v);
    let part = super::save_arg::take_msg();
    let chain = super::save_arg::take_chain_msg().filter(|_| v.msg.is_some()).or_else(|| part.as_ref().and_then(|_| super::save_arg::chain_msg(world, v)));
    let msg_chain = chain.is_some();
    if HOLD_NAMES.get()
        && let Some(m) = chain.as_ref().or(part.as_ref()).and_then(|b| ProtoEntity::decode(b, Limits::NONE).ok())
    {
        crate::entity::msg_pool::hold_name_ids(world, &m);
    }
    let this_node = super::items::take_this().or_else(|| super::born::given(world, v));
    let mut obs = Observed { calls, msg: chain.or(part), msg_chain, unmodelled, this_node, ..observe(world, v, ret, cfg.excludes, brains) };
    // built alive (`build_nodes`): this kill is one vanilla's dead node never took
    if let Some(n) = v.pre.nodes.iter().find(|n| n.destroyed && n.id.is_some_and(|id| obs.destroyed.contains(&id))) {
        return Err(reason::detail(reason::not_settable(format!("{}.IsDestroyed", n.ty)), "destroyed before the call, which kills it again"));
    }
    super::answers::take_into(&mut obs);
    Ok(obs)
}

thread_local! {
    static HOLD_NAMES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn entity(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied().filter(|&e| world.get_entity(e).is_ok())
}

pub(super) fn decode(b64: &str) -> Result<ProtoEntity, String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
    ProtoEntity::decode(&bytes, Limits::NONE).map_err(|e| format!("save: {e:?}"))
}

/// Saved nodes as a load would make them, `loaded` in place of `this`' own; then save-less ones from `prefabID` and the
/// recorded pose (a child another node's spawn already made is kept). Bench entities are parked by now.
fn build_nodes(world: &mut World, v: &Vector, loaded: Option<&ProtoEntity>) -> Result<(), String> {
    // killed before the call, yet ours would build it alive; one without a net id is never built
    // (a fn that never reads IsDestroyed can't tell)
    let blind = super::reads::read_by_vanilla(&v.f, "pre this.IsDestroyed: destroyed") == Some(false);
    if let Some(n) = v.pre.nodes.iter().find(|n| n.destroyed && n.id.is_some() && !blind) {
        return Err(reason::detail(reason::not_settable(format!("{}.IsDestroyed", n.ty)), "destroyed before the call"));
    }
    let save = |n: &Node| match loaded.filter(|_| n.id == v.ent) {
        Some(r) => Some(Ok(r.clone())),
        None => n.save.as_deref().map(decode),
    };
    let mut records = v.pre.nodes.iter().chain(&v.around).filter_map(save).collect::<Result<Vec<_>, _>>()?;
    super::racked::add_guns(world, &mut records);
    super::hold::parents_first(&mut records);
    HOLD_NAMES.set(crate::entity::msg_pool::prime_name_ids(world, v.pre.names, &records));
    // held before ServerInit, which may cache the rotation (a crane's, a ship's, the heli's)
    crate::persist::load::spawn_records(world, &records, &mut |world| {
        for n in v.pre.nodes.iter().filter(|n| n.save.is_some()) {
            hold_rotation(world, n);
        }
    })?;
    if let Some(e) = loaded.and(v.ent).and_then(|id| entity(world, id)) {
        crate::entity::saved::load_rotation(world, e);
    }
    for r in &records {
        super::hold::shelters(world, r);
        super::hold::held_ids(world, r);
        if let Some(e) = r.base_networkable.as_deref().and_then(|b| entity(world, b.uid.0)) {
            super::hold::no_container_uid(world, e, r);
            super::hold::pooled_token(world, e);
            super::hold::pedals(world, e, r);
            super::hold::spinning(world, e, r);
        }
    }
    for n in &v.pre.nodes {
        if let Some(e) = n.id.and_then(|id| entity(world, id)) {
            super::hold::null_text(world, e, n)?;
            super::hold::in_bench(world, e, n);
            super::hold::craft_clock(world, e, n, &records);
        }
    }
    for n in &v.around {
        if let (Some(e), Some(flags)) = (n.id.and_then(|id| entity(world, id)), n.v.get("flags")) {
            super::fields::set(world, e, "flags", flags)?;
        }
    }
    super::hold::research_clock(world, v, &records);
    records.iter().for_each(|r| hold_no_group(world, r));
    records.iter().for_each(|r| hold_active_item(world, r));
    records.iter().for_each(|r| hold_server_fall(world, r));
    super::seat::mount(world, v)?;
    for n in v.pre.nodes.iter().filter(|n| n.save.is_none()) {
        let Some(id) = n.id else { continue };
        if entity(world, id).is_some() {
            continue;
        }
        let prefab = n.v.get("prefabID").and_then(Value::as_u64).ok_or_else(|| format!("node {}#{id}: no save, no prefabID", n.ty))?;
        let pos = n.v.get("transform.position").and_then(<crate::math::Vec3 as super::FromValue>::from_value).unwrap_or_default();
        let rot = n.v.get("transform.rotation").and_then(<rsf_physics::Quat as super::FromValue>::from_value);
        let euler = rot.map(crate::math::unity::euler_angles).map(|r| crate::math::Vec3::new(r.x, r.y, r.z)).unwrap_or_default();
        let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
        let e = crate::entity::spawn::create_prefab_as(world, Some(NetId(id)), prefab as u32, pos, euler, one)
            .ok_or_else(|| format!("node {}#{id}: prefab {prefab} not spawnable", n.ty))?;
        crate::lifecycle::server_init(world, e);
        crate::lifecycle::spawned(world, e);
        crate::vehicle::spawned::after_base_spawn(world, e, false);
    }
    crate::vehicle::modular_car::vector_items::restore(world, v)
}

/// A saved node's recorded `transform.rotation` as the quaternion its transform holds: the save
/// keeps only Euler angles, whose round trip is ulps off (`bounds::StoredRotation`).
fn hold_rotation(world: &mut World, n: &rsf_vectors::format::Node) {
    let (Some(id), Some(q)) = (n.id, n.v.get("transform.rotation").and_then(<rsf_physics::Quat as super::FromValue>::from_value)) else {
        return;
    };
    let Some(e) = entity(world, id) else { return };
    // the recorded rotation is the world one; a car hierarchy's restored child, and a seat on its
    // vehicle's root, keep the load's parent-local `localRotation = Quaternion.Euler(rot)`
    // (unwinding the world one is ulps off). TODO: other restored children (a crane's container,
    // a saddle on a bone) still hold the world one, which their own readers rely on.
    let root_seat = crate::children::parent_bone_of(world, e)
        .is_some_and(|(p, bone)| bone == 0 && (is_mountable(world, e) || crate::deployable::ctx::is(world, p, "PlayerBoat")));
    let q = if crate::vehicle::car_pose_vector::local_child(world, e) || root_seat {
        // a module's socket quaternion, which its Euler rebuilds ulps off
        let local = n.v.get("transform.localRotation").and_then(<rsf_physics::Quat as super::FromValue>::from_value);
        let Some(local) = local else { return };
        local
    } else {
        q
    };
    if let Some(euler) = world.get::<crate::entity::Transform>(e).map(|t| t.rotation) {
        world.entity_mut(e).insert(crate::entity::bounds::StoredRotation { q, euler });
    }
}

fn is_mountable(world: &World, e: Entity) -> bool {
    let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id);
    prefab.is_some_and(|p| world.resource::<crate::truth::Prefabs>().get(p).is_some_and(|i| i.is("BaseMountable")))
}

/// A save without a group was taken mid-spawn (inside ServerInit, before UpdateNetworkGroup); the
/// restore's ServerInit joined one, so the node leaves it again.
fn hold_no_group(world: &mut World, r: &ProtoEntity) {
    let Some(id) = r.base_networkable.as_ref().filter(|b| b.group == 0).map(|b| b.uid.0) else { return };
    let Some(e) = entity(world, id) else { return };
    let Some(g) = world.get_mut::<Networkable>(e).and_then(|mut n| n.group.take()) else { return };
    world.resource_mut::<crate::entity::groups::Groups>().leave(g, NetId(id));
}

/// Bench shim, never server code: pre is a live player's runtime state, and its `svActiveItemID`
/// reaches the save as `basePlayer.heldEntity` (BasePlayer.cs:10080) but no Load rebuilds it.
fn hold_active_item(world: &mut World, r: &ProtoEntity) {
    let (Some(bn), Some(bp)) = (r.base_networkable.as_ref(), r.base_player.as_ref()) else { return };
    let Some(e) = entity(world, bn.uid.0).filter(|_| bp.held_entity.0 != 0) else { return };
    if let Some(mut inv) = world.get_mut::<crate::entity::inventory::PlayerInventory>(e) {
        inv.active_item = bp.held_entity.0;
    }
}

/// Bench shim, never server code: pre is a live player's state, and the sleeper load drops the
/// `ServerFall` it still had. The flag only: arming `Player.fall` would start its invoke.
fn hold_server_fall(world: &mut World, r: &ProtoEntity) {
    use crate::entity::player::flags::SERVER_FALL;
    let (Some(bn), Some(bp)) = (r.base_networkable.as_ref(), r.base_player.as_ref()) else { return };
    let Some(e) = entity(world, bn.uid.0).filter(|_| bp.player_flags & SERVER_FALL != 0) else { return };
    if let Some(mut p) = world.get_mut::<crate::entity::player::Player>(e) {
        p.set(SERVER_FALL, true);
    }
}

/// `brains`: the brain components' fields (`gen2::observe`), by (host, `at`).
fn observe(world: &World, v: &Vector, ret: Option<Json>, excludes: &Excludes, mut brains: HashMap<(u64, String), Map<String, Value>>) -> Observed {
    let mut obs = Observed { ret, ..Default::default() };
    let clock = world.resource::<SimTime>();
    let info = crate::entity::save::SaveInfo::disk(clock.seconds(), clock.frame);
    for n in &v.pre.nodes {
        let Some(id) = n.id else { continue };
        let Some(e) = entity(world, id) else {
            obs.destroyed.insert(id);
            continue;
        };
        let saved = v.post.node(id).filter(|p| p.save.is_some()).unwrap_or(n);
        let info = crate::entity::save::SaveInfo { real: saved.save_rt.as_ref().and_then(<f32 as super::FromValue>::from_value), ..info };
        if n.save.is_some()
            && let Some(bytes) = crate::entity::save::save(world, e, info).and_then(|p| p.to_bytes().ok())
        {
            obs.saves.insert(id, bytes);
        }
        let mut fields = read_fields(world, e, None, n, v.post.node(id), excludes);
        fields.extend(brains.remove(&(id, String::new())).unwrap_or_default().into_iter().filter(|(k, _)| !excludes.field_excluded(k)));
        fields.retain(|k, _| n.v.get(k).is_none_or(|was| !unread_ref(v, k, was)));
        obs.nodes.insert(id, fields);
    }
    for n in &v.pre.nodes {
        let Some((host, at)) = n.part() else { continue };
        let Some(e) = entity(world, host) else { continue };
        let mut fields = read_fields(world, e, Some(at), n, v.post.part(host, at), excludes);
        fields.extend(brains.remove(&(host, at.to_owned())).unwrap_or_default().into_iter().filter(|(k, _)| !excludes.field_excluded(k)));
        obs.parts.insert((host, at.to_owned()), fields);
    }
    for k in v.pre.s.keys().filter(|k| !excludes.static_excluded(k)) {
        if let Some(val) = fields::read_static(world, k) {
            obs.statics.insert(k.clone(), val);
        }
    }
    if v.pre.rng.is_some() {
        obs.rng = world.get_resource::<Shared>().map(|s| s.g.s.map(i64::from));
    }
    obs
}

/// The fields pre or post names that ours registers, read off `e` (a component's under `at.`).
fn read_fields(world: &World, e: Entity, at: Option<&str>, pre: &Node, post: Option<&Node>, excludes: &Excludes) -> Map<String, Value> {
    let keys: BTreeMap<&String, ()> = pre.v.keys().chain(post.into_iter().flat_map(|p| p.v.keys())).map(|k| (k, ())).collect();
    keys.into_keys()
        .filter(|k| !excludes.field_excluded(k))
        .filter_map(|k| {
            let path = at.map_or_else(|| k.clone(), |at| format!("{at}.{k}"));
            // a registered field with no state left on `e` (a destroyed container's items) is the null vanilla wrote
            let gone = || (post.and_then(|p| p.v.get(k)) == Some(&Value::Null) && fields::registered(&path)).then_some(Value::Null);
            Some((k.clone(), fields::read(world, e, &path).or_else(gone)?))
        })
        .collect()
}

fn restore(world: &mut World, before: Before) {
    super::gen2::release(world);
    super::hold::release(world);
    // thread-local: the next vector's insert would send this one's to a container of the same uid
    drop(crate::item::container_log::take_added());
    // a vector's `isRestoringFromSave` sets it; the booted bench has none
    world.remove_resource::<crate::stability::LoadingSave>();
    crate::clocks::fixed::set_step(world, None);
    crate::clocks::fixed::set_last_step(world, None);
    for (name, old) in &before.undo {
        crate::conn::convars::get_or_set(world, name, Some(old));
    }
    super::world_size::restore(world);
    if let (Some(seed), Some(mut w)) = (before.seed, world.get_resource_mut::<crate::world::WorldInfo>()) {
        w.seed = seed;
    }
    if let (Some(s), Some(mut p)) = (before.states, world.get_resource_mut::<crate::persist::Persist>()) {
        p.states = s;
    }
    if let Some(z) = before.zones {
        world.insert_resource(z);
    }
    if !before.shared {
        world.remove_resource::<Shared>();
    }
    if !before.handler {
        world.remove_resource::<crate::entity::invoke_handler::InvokeHandler>();
    }
    if !before.contacts {
        world.remove_resource::<crate::notify::contacts::Contacts>();
    }
    if !before.missions {
        world.remove_resource::<crate::notify::missions::Missions>();
    }
    match before.streams {
        Some(s) => world.insert_resource(s),
        None => _ = world.remove_resource::<crate::rand::SimStreams>(),
    }
    match before.pins {
        Some(p) => world.insert_resource(p),
        None => _ = world.remove_resource::<crate::gather::pins::SpawnPins>(),
    }
    world.remove_resource::<crate::probe::trace::Trace>();
    match before.skew {
        Some(s) => world.insert_resource(RealTimeSkew(s)),
        None => _ = world.remove_resource::<RealTimeSkew>(),
    }
    world.insert_resource(before.time);
    if let Some(s) = before.start {
        world.insert_resource(s);
    }
    let new: Vec<Entity> = world.query::<Entity>().iter(world).filter(|e| !before.entities.contains(e)).collect();
    // a parent's despawn takes its children: their own queued despawns then fail, harmlessly
    let handler = world.get_resource::<FallbackErrorHandler>().copied();
    world.insert_resource(FallbackErrorHandler(bevy_ecs::error::ignore));
    for e in new {
        if world.get_entity(e).is_ok() {
            crate::entity::colliders::remove_colliders(world, e);
            // `Farming` is keyed by net id: a later vector reusing the id would see this growable
            crate::farming::on_kill(world, e);
        }
        if let Some(n) = world.get::<Networkable>(e).cloned() {
            world.resource_mut::<NetIndex>().0.remove(&n.id);
            if let Some(g) = n.group {
                world.resource_mut::<crate::entity::groups::Groups>().leave(g, n.id);
            }
        }
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
    world.flush();
    match handler {
        Some(h) => world.insert_resource(h),
        None => _ = world.remove_resource::<FallbackErrorHandler>(),
    }
    super::park::unpark(world, before.parked);
    super::save_arg::disconnect_viewers(world, &|e| before.entities.contains(&e));
    super::subscribers::release(world);
    let index = world.resource_mut::<NetIndex>().into_inner();
    index.0.retain(|_, e| before.entities.contains(e));
    index.1.shelters = before.shelters;
    world.insert_resource(before.ids);
    world.insert_resource(Outbox::default());
}
