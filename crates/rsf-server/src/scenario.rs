//! `+rsf.scenario <file>`: tools/tap Scenario.cs's directed scenarios on ours — lines
//! `<frame> <command>` run that many sim frames after boot (`+rsf.lockstep` makes a frame vanilla
//! det mode's), console commands or the scenario helpers: `rsf.spawn`, `rsf.plant` (Spawn, then
//! SetParent), `rsf.set`/`rsf.call` for the farming and signs members their scenarios use, and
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
        steps.push((f.parse().map_err(|e| format!("scenario frame {f:?}: {e}"))?, cmd.trim().to_owned()));
    }
    steps.sort_by_key(|s| s.0);
    world.insert_resource(Scenario { steps, ..Default::default() });
    Ok(())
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
        "rsf.end" => {
            let saved = crate::persist::save_now(world);
            tracing::info!("scenario end: saved {saved}");
            std::process::exit(if saved { 0 } else { 1 });
        }
        _ => crate::console::run_server(world, cmd).unwrap_or_default(),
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
    let e = crate::entity::spawn::create_prefab(world, prefab, pos, euler, crate::math::Vec3::new(1.0, 1.0, 1.0))?;
    crate::building::unplanned::before_server_init(world, e);
    crate::lifecycle::server_init(world, e);
    crate::entity::network::send_network_update_immediate(world, e);
    crate::children::spawn_for(world, e);
    world.resource_mut::<Scenario>().tags.insert(tag.to_owned(), e);
    Some(e)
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
        _ => return format!("rsf.set: no field {field}"),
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
    let second = args.get(1).and_then(|t| find(world, t));
    if let Some(reply) = crate::base::door_scenario::call(world, e, method, args, player, second) {
        return format!("rsf.call {method} -> {reply}");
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
        "Fertilize" => with_farm(world, |fm, env| rsf_farm::growth::fertilize(fm, env, id)).is_some(),
        "PickFruit" => with_farm(world, |fm, env| rsf_farm::harvest::pick_fruit(fm, env, id, None, flag_arg(1))).is_some(),
        "RemoveDying" => with_farm(world, |fm, env| rsf_farm::harvest::remove_dying(fm, env, id, None)).is_some(),
        "ChangeState" => match args.first().and_then(|s| state(s)) {
            Some(s) => with_farm(world, |fm, env| rsf_farm::growth::change_state(fm, env, id, s, flag_arg(1), false)).is_some(),
            None => false,
        },
        _ => false,
    };
    if done { format!("rsf.call {method}") } else { format!("rsf.call: no {method}/{} on {tag}", args.len()) }
}
