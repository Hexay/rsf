//! `+rsf.scenario <file>`: tools/tap Scenario.cs's directed scenarios on ours — lines
//! `<frame> <command>` run that many sim frames after boot (`+rsf.lockstep` makes a frame vanilla
//! det mode's), console commands or the scenario helpers: `rsf.spawn`, `rsf.spawnat`, `rsf.plant`, `rsf.set`/`rsf.call`
//! (the members scenarios use), `rsf.give`, `rsf.tag`, `rsf.hit`, `rsf.dumpev` (`events::dump`),
//! `rsf.end` (save to `+rsf.persist`, exit), the vehicle commands (`vehicle::engine::scenario`).
//! Replies log as vanilla's `[rsf-tap] scenario` lines.

mod bot;
pub mod player;
pub(crate) mod rpc_arg;
mod tag;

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
    replies: Vec<(u32, String, String)>,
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

    /// Pending `extra` steps, each ahead of its frame's own (a world check's pinned physics).
    pub fn add_steps(&mut self, extra: Vec<(u32, String)>) {
        let rest = self.steps.split_off(self.next);
        let mut merged: Vec<(u32, bool, String)> = extra.into_iter().map(|(f, c)| (f, false, c)).chain(rest.into_iter().map(|(f, c)| (f, true, c))).collect();
        merged.sort_by_key(|s| (s.0, s.1));
        self.steps.extend(merged.into_iter().map(|(f, _, c)| (f, c)));
    }

    /// Each run step's `(frame, command, reply)`, for a world check.
    pub fn replies(&self) -> &[(u32, String, String)] {
        &self.replies
    }

    /// The tagged entities, by tag; `frame`: the scenario frame now running.
    pub fn tags(&self) -> (&HashMap<String, Entity>, u32) {
        (&self.tags, self.frame.saturating_sub(1))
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
        if let Some(mut s) = world.get_resource_mut::<Scenario>() {
            s.replies.push((f, cmd, reply));
        }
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
        "rsf.spawnat" => spawn_tagged(world, "rsf.spawnat", a(1), a(2), crate::math::Vec3::new(num(3), num(4), num(5)), num(6)),
        "rsf.plant" => plant(world, a(1), a(2), a(3), [num(4), num(5), num(6)]),
        "rsf.set" => set(world, a(1), a(2), a(3)),
        "rsf.call" => call(world, a(1), a(2), &args[3.min(args.len())..]),
        "rsf.give" => match find(world, a(1)) {
            Some(e) => {
                let (n, slot) = (a(3).parse().unwrap_or(1), a(4).parse().unwrap_or(-1));
                let ok = crate::base::oven_scenario::give(world, e, a(2), n, slot)
                    .or_else(|| crate::vehicle::engine::scenario::give(world, e, a(2), n, slot))
                    .unwrap_or_else(|| crate::deployable::scenario_give(world, e, a(2), n, a(4)));
                format!("rsf.give {} -> {}", a(2), if ok { "True" } else { "False" })
            }
            None => format!("rsf.give: no {}/{}", a(1), a(2)),
        },
        "rsf.wire" => {
            let node = |t: &str| find(world, t).filter(|&e| crate::io::node_id(world, e).is_some());
            let Some((from, to)) = node(a(1)).zip(node(a(3))) else { return "rsf.wire: not IO entities".into() };
            let (out, inp) = (a(2).parse().unwrap_or(0), a(4).parse().unwrap_or(0));
            crate::io::wire::connect_plain(world, from, to, out, inp);
            "rsf.wire ok".into()
        }
        "rsf.dumpev" => format!("rsf.dumpev {}", crate::events::dump::request(world)),
        "rsf.dumpplayer" => format!("rsf.dumpplayer {}", player::dump(world)),
        "rsf.dumpnpc" => format!("rsf.dumpnpc {}", crate::npc::brain::dump::dump(world)),
        "rsf.tag" => tag::tag(world, a(1), a(2), (args.len() >= 6).then(|| crate::math::Vec3::new(num(3), num(4), num(5)))),
        "rsf.hit" => crate::combat::hit::scenario_hit(world, find(world, a(1)), find(world, a(2)), num(3), a(4), a(5), a(6) == "gather"),
        "rsf.end" => {
            let saved = crate::persist::save_now(world);
            tracing::info!("scenario end: saved {saved}");
            crate::probe::trace::finish(world);
            std::process::exit(i32::from(!saved));
        }
        _ => crate::vehicle::engine::scenario::run(world, &args, find)
            .or_else(|| crate::npc::talking::scenario::talk(world, &args, find))
            .or_else(|| crate::console::run_server(world, cmd)).unwrap_or_default(),
    }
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
        let e = bot::player(world, prefab, pos, euler)?;
        world.resource_mut::<Scenario>().tags.insert(tag.to_owned(), e);
        return Some(e);
    }
    let e = crate::entity::spawn::create_entity(world, prefab, pos, euler)?;
    world.resource_mut::<Scenario>().tags.insert(tag.to_owned(), e);
    Some(e)
}

fn spawn(world: &mut World, tag: &str, path: &str, x: f32, z: f32, yaw: f32, dy: f32) -> String {
    let y = world.resource::<crate::world::WorldInfo>().height.height(x, z) + dy;
    spawn_tagged(world, "rsf.spawn", tag, path, crate::math::Vec3::new(x, y, z), yaw)
}

fn spawn_tagged(world: &mut World, cmd: &str, tag: &str, path: &str, pos: crate::math::Vec3, yaw: f32) -> String {
    match create(world, tag, path, pos, crate::math::Vec3::new(0.0, yaw, 0.0)) {
        Some(e) => format!("{cmd} {tag} = {}", net_id(world, e).unwrap_or(0)),
        None => format!("{cmd}: no prefab {path}"),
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
            let set = crate::npc::scenario::set(world, e, field, value)
                .or_else(|| crate::deployable::quarry::scenario::set(world, e, field, value))
                .or_else(|| crate::io::biofuel::scenario_set(world, e, field, value))
                .or_else(|| crate::spawn_group::puzzle_scenario::set(world, e, field, value))
                .or_else(|| crate::events::excavator_signal::scenario_set(world, e, field, value))
                .or_else(|| crate::deployable::excavator::scenario::set(world, e, field, value))
                .or_else(|| crate::autoturret::scenario::set(world, e, field, value)).or_else(|| crate::vehicle::engine::scenario::set(world, e, field, value));
            match set.or_else(|| crate::deployable::display::vending_scenario::set(world, e, field, value, other)) {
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
        "Reserved8" => RESERVED8,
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
    if let Some(reply) = player::call(world, e, method, args) {
        return if reply.is_empty() { format!("rsf.call {method}") } else { format!("rsf.call {method} -> {reply}") };
    }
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
    let reply = crate::base::oven_scenario::call(world, e, method).or_else(|| crate::events::excavator_signal::scenario_call(world, e, method))
        .or_else(|| crate::deployable::excavator::scenario::call(world, e, method));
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
        "OnDeployed" | "CollectWater" | "SetStirred" => crate::io::scenario_call(world, e, method, flag_arg(0)),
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
        "UpdateActiveItem" => {
            let uid = args.first().and_then(|a| a.split_once('/')).and_then(|(t, rest)| crate::deployable::racks::scenario::item_ref(world, find(world, t)?, rest));
            uid.map(|uid| crate::entity::inventory::update_active_item(world, e, uid)).is_some()
        }
        "Fertilize" => with_farm(world, |fm, env| rsf_farm::growth::fertilize(fm, env, id)).is_some(),
        "PickFruit" => with_farm(world, |fm, env| rsf_farm::harvest::pick_fruit(fm, env, id, None, flag_arg(1))).is_some(),
        "RemoveDying" => with_farm(world, |fm, env| rsf_farm::harvest::remove_dying(fm, env, id, None)).is_some(),
        "ChangeState" => match args.first().and_then(|s| state(s)) {
            Some(s) => with_farm(world, |fm, env| rsf_farm::growth::change_state(fm, env, id, s, flag_arg(1), false)).is_some(),
            None => false,
        },
        _ => {
            let third = args.get(2).and_then(|t| find(world, t));
            crate::npc::scenario::call(world, e, method, args, third).unwrap_or(false)
                || crate::events::heli::scenario_call(world, e, method, args)
                || crate::events::cargo::scenario_call(world, e, method, args)
                || crate::events::ch47::scenario_call(world, e, method, args)
                || crate::events::bradley::scenario_call(world, e, method, args)
                || crate::events::f15::scenario_call(world, e, method)
                || crate::autoturret::scenario::call(world, e, method, args).unwrap_or(false)
                || crate::events::hunt::scenario_call(world, e, method, player)
                || crate::vehicle::engine::scenario::call(world, e, method, player, args)
                || args.first().and_then(|a| rpc_arg::parse(world, a)).is_some_and(|(p, body)| crate::deployable::scenario_rpc(world, e, method, p, &body))
        }
    };
    if done { format!("rsf.call {method}") } else { format!("rsf.call: no {method}/{} on {tag}", args.len()) }
}
