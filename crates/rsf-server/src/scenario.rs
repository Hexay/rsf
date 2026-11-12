//! `+rsf.scenario <file>`: tools/tap Scenario.cs's directed scenarios on ours — lines
//! `<frame> <command>` run that many sim frames after boot (`+rsf.lockstep` makes a frame vanilla
//! det mode's), console commands or the scenario helpers: `rsf.spawn`, `rsf.plant`, `rsf.set`/`rsf.call`
//! (the members scenarios use), `rsf.give`, `rsf.tag`, `rsf.hit`, `rsf.dumpev` (`events::dump`),
//! `rsf.end` (save to `+rsf.persist`, exit). Replies log as vanilla's `[rsf-tap] scenario` lines.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use crate::entity::Transform;
use crate::farming::{net_id, with_farm};

#[derive(Resource, Debug, Default)]
pub struct Scenario {
    steps: Vec<(u32, String)>,
    next: usize,
    frame: u32,
    tags: HashMap<String, Entity>,
}

pub fn load(world: &mut World, path: &std::path::Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut steps = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (f, cmd) = line.split_once(' ').ok_or_else(|| format!("scenario line {line:?}"))?;
        steps.extend(frames(f)?.into_iter().map(|f| (f, cmd.trim().to_owned())));
    }
    steps.sort_by_key(|s| s.0);
    world.insert_resource(Scenario::from_steps(steps));
    Ok(())
}

/// `<f>` or `<from>-<to>/<step>` (every step-th frame from `from` to `to` inclusive), as the tap.
fn frames(s: &str) -> Result<Vec<u32>, String> {
    let p = |x: &str| x.parse::<u32>().map_err(|e| format!("scenario frame {s:?}: {e}"));
    let Some((range, step)) = s.split_once('/') else { return Ok(vec![p(s)?]) };
    let (from, to) = range.split_once('-').ok_or_else(|| format!("scenario frame {s:?}"))?;
    Ok((p(from)?..=p(to)?).step_by(p(step)?.max(1) as usize).collect())
}

impl Scenario {
    /// `(frame, command)` steps, in run order.
    pub fn from_steps(steps: Vec<(u32, String)>) -> Self {
        Self { steps, ..Default::default() }
    }
}

/// Each sim frame: the steps now due.
pub fn frame(world: &mut World) {
    let Some(mut s) = world.get_resource_mut::<Scenario>() else { return };
    let f = s.frame;
    s.frame += 1;
    loop {
        let Some(mut s) = world.get_resource_mut::<Scenario>() else { return };
        let Some((at, cmd)) = s.steps.get(s.next).cloned().filter(|(at, _)| *at <= f) else { return };
        s.next += 1;
        let reply = run(world, &cmd);
        tracing::info!("scenario f{f} (step {at}): {cmd} -> {reply}");
    }
}

fn run(world: &mut World, cmd: &str) -> String {
    // ConsoleSystem's split: whitespace, a "quoted" argument kept whole
    let args: Vec<String> = cmd.split('"').enumerate().flat_map(|(i, part)| {
        if i % 2 == 1 { vec![part.to_owned()] } else { part.split_whitespace().map(str::to_owned).collect() }
    }).collect();
    let a = |i: usize| args.get(i).map_or("", String::as_str);
    let num = |i: usize| a(i).parse::<f32>().unwrap_or(0.0);
    match a(0) {
        "rsf.spawn" => spawn(world, a(1), a(2), num(3), num(4), num(5), num(6)),
        "rsf.plant" => plant(world, a(1), a(2), a(3), [num(4), num(5), num(6)]),
        "rsf.set" => set(world, a(1), a(2), a(3)),
        "rsf.call" => call(world, a(1), a(2), &args[3.min(args.len())..]),
        "rsf.give" => match find(world, a(1)) {
            Some(e) => {
                let n = a(3).parse().unwrap_or(1);
                let ok = crate::base::oven_scenario::give(world, e, a(2), n, a(4).parse().unwrap_or(-1))
                    .unwrap_or_else(|| crate::deployable::scenario_give(world, e, a(2), n, a(4)));
                format!("rsf.give {} -> {}", a(2), if ok { "True" } else { "False" })
            }
            None => format!("rsf.give: no {}/{}", a(1), a(2)),
        },
        "rsf.dumpev" => format!("rsf.dumpev {}", crate::events::dump::dump(world)),
        "rsf.tag" => tag(world, a(1), a(2)),
        "rsf.hit" => crate::combat::hit::scenario_hit(world, find(world, a(1)), find(world, a(2)), num(3), a(4), a(5)),
        "rsf.end" => {
            let saved = crate::persist::save_now(world);
            tracing::info!("scenario end: saved {saved}");
            std::process::exit(i32::from(!saved));
        }
        _ => crate::console::run_server(world, cmd).unwrap_or_default(),
    }
}

/// The newest (highest net id) entity of C# type `ty` under `tag`.
fn tag(world: &mut World, tag: &str, ty: &str) -> String {
    let newest = crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable), (), _>(world, |q, w| {
        let prefabs = w.resource::<crate::truth::Prefabs>();
        q.iter(w).filter(|(_, n)| prefabs.get(n.prefab_id).is_some_and(|p| p.type_name == ty)).max_by_key(|(_, n)| n.id.0).map(|(e, n)| (e, n.id.0))
    });
    let Some((e, id)) = newest else { return format!("rsf.tag: no {ty}") };
    if let Some(mut s) = world.get_resource_mut::<Scenario>() {
        s.tags.insert(tag.to_owned(), e);
    }
    format!("rsf.tag {tag} = {id}")
}

fn find(world: &World, tag: &str) -> Option<Entity> {
    match tag.strip_prefix('#') {
        Some(id) => crate::farming::entity_of(world, id.parse().ok()?),
        None => world.get_resource::<Scenario>()?.tags.get(tag).copied(),
    }
}

/// `CreateEntity(prefab, pos, rot)` + `Spawn` (ServerInit, first network update).
fn create(world: &mut World, tag: &str, path: &str, pos: crate::math::Vec3, euler: crate::math::Vec3) -> Option<Entity> {
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(path)?;
    if prefab == crate::entity::player::PLAYER_PREFAB {
        let e = player(world, prefab, pos, euler)?;
        world.resource_mut::<Scenario>().tags.insert(tag.to_owned(), e);
        return Some(e);
    }
    let e = crate::entity::spawn::create_prefab(world, prefab, pos, euler, crate::math::Vec3::new(1.0, 1.0, 1.0))?;
    crate::building::unplanned::before_server_init(world, e);
    crate::lifecycle::server_init(world, e);
    crate::spawn_group::npc_server_init(world, e);
    crate::entity::network::send_network_update_immediate(world, e);
    crate::children::spawn_for(world, e);
    world.resource_mut::<Scenario>().tags.insert(tag.to_owned(), e);
    Some(e)
}

/// A connectionless `player.prefab` (a bot): an empty sleeper record, woken with `StartHealth`.
fn player(world: &mut World, prefab: u32, pos: crate::math::Vec3, euler: crate::math::Vec3) -> Option<Entity> {
    use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, BasePlayer};
    let info = world.resource::<crate::truth::Prefabs>().get(prefab)?.clone();
    let id = world.resource_mut::<crate::entity::NetIds>().take();
    let terrain = world.resource::<crate::world::WorldInfo>().height.height(pos.x, pos.z);
    let range = crate::entity::spawn::network_range(&info);
    let group = world.resource::<crate::entity::visibility::VisibilityGrid>().group_id(pos, terrain, range);
    let mut rec = crate::entity::spawn::network_template(world, prefab, &info, crate::math::Vec3::new(1.0, 1.0, 1.0));
    rec.base_networkable = Some(Box::new(BaseNetworkable { uid: rsf_proto::generated::global::NetworkableId(id.0), group, prefab_id: prefab }));
    rec.base_entity = Some(Box::new(BaseEntity { pos: pos.proto(), rot: euler.proto(), ..Default::default() }));
    let userid = bot_id(world);
    rec.base_player = Some(Box::new(BasePlayer { userid, name: Some(userid.to_string()), ..Default::default() }));
    let e = crate::persist::sleeper::spawn(world, &rec);
    crate::persist::sleeper::load(world, e, &rec);
    let health = crate::rand::range(world, "BasePlayer.StartHealth", 50.0, 60.0);
    let mut p = world.get_mut::<crate::entity::player::Player>(e)?;
    p.set(crate::entity::player::flags::SLEEPING, false);
    p.health = health;
    crate::entity::colliders::set_player_shape(world, e);
    crate::entity::bot_colliders::add(world, e);
    Some(e)
}

/// port: BasePlayer.ServerInit's bot `userID` — the highest free id below the used ones
/// (`ReserveBotIds`' `freeBotIds`), else the next past them. Killed bots' ids are not returned.
#[crate::probe::hit]
fn bot_id(world: &mut World) -> u64 {
    // NPC players keep theirs in the restored record
    let npcs: Vec<u64> = world.query::<&crate::entity::saved::Restored>().iter(world).filter_map(|r| Some(r.0.base_player.as_ref()?.userid)).collect();
    let players = world.query::<&crate::entity::player::Player>().iter(world).map(|p| p.userid).collect::<Vec<_>>();
    let mut used: Vec<u64> = npcs.into_iter().chain(players).filter(|&u| u != 0 && u < 10_000_000).collect();
    used.sort_unstable();
    let mut next = 1;
    let mut free = None;
    for u in used {
        if u > next {
            free = Some(u - 1);
        }
        next = next.max(u + 1);
    }
    free.unwrap_or(next)
}

fn spawn(world: &mut World, tag: &str, path: &str, x: f32, z: f32, yaw: f32, dy: f32) -> String {
    let y = world.resource::<crate::world::WorldInfo>().height.height(x, z) + dy;
    match create(world, tag, path, crate::math::Vec3::new(x, y, z), crate::math::Vec3::new(0.0, yaw, 0.0)) {
        Some(e) => format!("rsf.spawn {tag} = {}", net_id(world, e).unwrap_or(0)),
        None => format!("rsf.spawn: no prefab {path}"),
    }
}

/// As Planner.DoBuild: at the parent-local point with the parent's rotation, Spawn, then SetParent.
fn plant(world: &mut World, tag: &str, parent: &str, path: &str, local: [f32; 3]) -> String {
    let Some(p) = find(world, parent) else { return format!("rsf.plant: no parent {parent}") };
    let pos = crate::parent::to_world(world, p, rsf_physics::v3(local[0], local[1], local[2]));
    let euler = world.get::<Transform>(p).map_or(crate::math::Vec3::new(0.0, 0.0, 0.0), |t| t.rotation);
    let Some(e) = create(world, tag, path, pos.into(), euler) else { return format!("rsf.plant: no prefab {path}") };
    crate::farming::parent::set_parent(world, e, p);
    format!("rsf.plant {tag} = {}", net_id(world, e).unwrap_or(0))
}

fn set(world: &mut World, tag: &str, field: &str, value: &str) -> String {
    let Some(e) = find(world, tag) else { return format!("rsf.set: no {tag}") };
    let bad = || format!("rsf.set: bad {tag} {value}");
    match field {
        "soilSaturation" => {
            let (Some(id), Ok(v)) = (net_id(world, e), value.parse::<i32>()) else { return bad() };
            with_farm(world, |fm, _| fm.planters.get_mut(&id).map(|p| p.soil_saturation = v));
        }
        "<OwnerID>k__BackingField" => {
            let Ok(v) = value.parse::<u64>() else { return bad() };
            crate::deployable::signs::access::set_owner(world, e, v);
        }
        "playerFlags" if value == "IsAdmin" => {
            let Some(mut p) = world.get_mut::<crate::entity::player::Player>(e) else { return bad() };
            p.flags = crate::entity::player::flags::IS_ADMIN;
        }
        _ => {
            let other = find(world, value);
            match crate::deployable::display::vending_scenario::set(world, e, field, value, other) {
                Some(true) => {}
                Some(false) => return bad(),
                None => return format!("rsf.set: no field {field}"),
            }
        }
    }
    "rsf.set ok".into()
}

/// `BaseEntity.Flags` by name.
fn flag(name: &str) -> Option<i32> {
    use crate::base::flags::*;
    Some(match name {
        "On" => ON,
        "Locked" => LOCKED,
        "Reserved1" => RESERVED1,
        "Reserved3" => RESERVED3,
        "Reserved4" => RESERVED4,
        "Busy" => BUSY,
        _ => return None,
    })
}

/// `PlantProperties.State` by name.
fn state(name: &str) -> Option<i32> {
    ["Seed", "Seedling", "Sapling", "Crossbreed", "Mature", "Fruiting", "Ripe", "Dying"].iter().position(|s| *s == name).map(|i| i as i32)
}

fn call(world: &mut World, tag: &str, method: &str, args: &[String]) -> String {
    let Some(e) = find(world, tag) else { return format!("rsf.call: no {tag}") };
    let Some(id) = net_id(world, e) else { return format!("rsf.call: no net id {tag}") };
    let flag_arg = |i: usize| args.get(i).is_some_and(|a| a.eq_ignore_ascii_case("true"));
    let player = args.first().and_then(|t| find(world, t));
    if let Some(reply) = crate::deployable::signs::scenario::call(world, e, method, player) {
        return format!("rsf.call {method} -> {reply}");
    }
    if let Some(reply) = crate::deployable::scenario_call(world, e, method, args, player) {
        return if reply.is_empty() { format!("rsf.call {method}") } else { format!("rsf.call {method} -> {reply}") };
    }
    let second = args.get(1).and_then(|t| find(world, t));
    if let Some(reply) = crate::base::door_scenario::call(world, e, method, args, player, second) {
        return format!("rsf.call {method} -> {reply}");
    }
    let reply = crate::base::oven_scenario::call(world, e, method);
    let reply = reply.or_else(|| crate::deployable::display::vending_scenario::call(world, e, method, args, player)).or_else(|| {
        let item = |a: &String| a.split_once('/').and_then(|(t, rest)| crate::deployable::racks::scenario::item_ref(world, find(world, t)?, rest));
        let items = [0, 1].map(|i| args.get(i).and_then(item));
        crate::deployable::racks::scenario::call(world, e, method, args, [player, second], items)
    });
    if let Some(reply) = reply {
        return if reply.is_empty() { format!("rsf.call {method}") } else { format!("rsf.call {method} -> {reply}") };
    }
    let done = match method {
        "SetFlagLocal" => match args.first().and_then(|f| flag(f)) {
            Some(f) => {
                crate::base::flags::set_local(world, e, f, flag_arg(1));
                true
            }
            None => false,
        },
        "Kill" => {
            crate::entity::kill::kill(world, e);
            true
        }
        "SetFuse" => match args.first().and_then(|s| s.parse::<f32>().ok()) {
            Some(fuse) => {
                crate::weapons::explosive::set_fuse(world, e, fuse);
                true
            }
            None => false,
        },
        "Explode" => {
            crate::weapons::explosive::explode_virtual(world, e);
            true
        }
        "Fertilize" => with_farm(world, |fm, env| rsf_farm::growth::fertilize(fm, env, id)).is_some(),
        "PickFruit" => with_farm(world, |fm, env| rsf_farm::harvest::pick_fruit(fm, env, id, None, flag_arg(1))).is_some(),
        "RemoveDying" => with_farm(world, |fm, env| rsf_farm::harvest::remove_dying(fm, env, id, None)).is_some(),
        "ChangeState" => match args.first().and_then(|s| state(s)) {
            Some(s) => with_farm(world, |fm, env| rsf_farm::growth::change_state(fm, env, id, s, flag_arg(1), false)).is_some(),
            None => false,
        },
        _ => crate::events::heli::scenario_call(world, e, method, args) || crate::events::cargo::scenario_call(world, e, method, args) || crate::events::ch47::scenario_call(world, e, method, args),
    };
    if done { format!("rsf.call {method}") } else { format!("rsf.call: no {method}/{} on {tag}", args.len()) }
}
