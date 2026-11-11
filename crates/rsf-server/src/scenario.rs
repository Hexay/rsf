//! `+rsf.scenario <file>`: tools/tap Scenario.cs's directed scenarios on ours — lines
//! `<frame> <command>` run that many sim frames after boot (`+rsf.lockstep` makes a frame vanilla
//! det mode's), console commands or the scenario helpers: `rsf.spawn`, `rsf.plant` (Spawn, then
//! SetParent), `rsf.set`/`rsf.call` for the farming members data/scenarios/farming.txt uses and
//! an explosive's `SetFuse`/`Explode`, `rsf.dumpev` (`events::dump`), and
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
        "rsf.dumpev" => format!("rsf.dumpev {}", crate::events::dump::dump(world)),
        "rsf.tag" => tag(world, a(1), a(2)),
        "rsf.end" => {
            let saved = crate::persist::save_now(world);
            tracing::info!("scenario end: saved {saved}");
            std::process::exit(if saved { 0 } else { 1 });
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
    let e = crate::entity::spawn::create_prefab(world, prefab, pos, euler, crate::math::Vec3::new(1.0, 1.0, 1.0))?;
    crate::building::unplanned::before_server_init(world, e);
    crate::lifecycle::server_init(world, e);
    crate::spawn_group::npc_server_init(world, e);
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
    let (Some(id), Ok(v)) = (find(world, tag).and_then(|e| net_id(world, e)), value.parse::<i32>()) else { return format!("rsf.set: bad {tag} {value}") };
    match field {
        "soilSaturation" => {
            with_farm(world, |fm, _| fm.planters.get_mut(&id).map(|p| p.soil_saturation = v));
            "rsf.set ok".into()
        }
        _ => format!("rsf.set: no field {field}"),
    }
}

/// `PlantProperties.State` by name.
fn state(name: &str) -> Option<i32> {
    ["Seed", "Seedling", "Sapling", "Crossbreed", "Mature", "Fruiting", "Ripe", "Dying"].iter().position(|s| *s == name).map(|i| i as i32)
}

fn call(world: &mut World, tag: &str, method: &str, args: &[String]) -> String {
    let Some(e) = find(world, tag) else { return format!("rsf.call: no {tag}") };
    let Some(id) = net_id(world, e) else { return format!("rsf.call: no net id {tag}") };
    let flag = |i: usize| args.get(i).is_some_and(|a| a.eq_ignore_ascii_case("true"));
    let done = match method {
        "SetFlagLocal" if args.first().map(String::as_str) == Some("On") => {
            crate::base::flags::set_local(world, e, crate::base::flags::ON, flag(1));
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
        // BaseCombatEntity.Hurt(amount, type, attacker, useProtection): Generic, no attacker
        "Hurt" => match args.first().and_then(|s| s.parse::<f32>().ok()) {
            Some(amount) => crate::events::heli::hurt_generic(world, e, amount, flag(3)),
            None => false,
        },
        "Fertilize" => with_farm(world, |fm, env| rsf_farm::growth::fertilize(fm, env, id)).is_some(),
        "PickFruit" => with_farm(world, |fm, env| rsf_farm::harvest::pick_fruit(fm, env, id, None, flag(1))).is_some(),
        "RemoveDying" => with_farm(world, |fm, env| rsf_farm::harvest::remove_dying(fm, env, id, None)).is_some(),
        "ChangeState" => match args.first().and_then(|s| state(s)) {
            Some(s) => with_farm(world, |fm, env| rsf_farm::growth::change_state(fm, env, id, s, flag(1), false)).is_some(),
            None => false,
        },
        _ => false,
    };
    if done { format!("rsf.call {method}") } else { format!("rsf.call: no {method}/{} on {tag}", args.len()) }
}
