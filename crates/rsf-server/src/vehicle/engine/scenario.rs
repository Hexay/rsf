//! tools/tap ScenarioInput.cs's vehicle commands on ours (the world check, docs/server/VEHICLES.md
//! § World check): `rsf.input <player> <buttons|-> [mouseDx]` (`serverInput.Flip`, then the mounted
//! seat's `PlayerServerInput`), `rsf.fuel <vehicle> <n>` (`AddFuel`), `rsf.dumpveh` ([`dump`]),
//! `rsf.give` into an engine storage's slot, `rsf.call <vehicle> AttemptMount <player> False` and
//! `rsf.call <player> EnsureDismounted`; `rsf.collide` and `rsf.pose` are ours only (vanilla's collisions and hull poses,
//! pinned).

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

pub(super) type Find =fn(&World, &str) -> Option<Entity>;

/// Vanilla's `GetSpeed` per (vehicle tag, scenario frame), from its dumps: the rigid body is
/// physics, so the world check answers `GetSpeed` with it.
#[derive(Resource, Debug, Default)]
pub struct SpeedPins(pub HashMap<(String, u32), f32>);

/// Vanilla's flags per (vehicle tag, scenario frame), from its dumps: a boat's body flags
/// (`Reserved7` stationary, `Reserved9` submerged) are physics, so the world check takes them.
#[derive(Resource, Debug, Default)]
pub struct FlagPins(pub HashMap<(String, u32), i32>);

/// Vanilla's body-side value per (tag, frame), from its dumps: a submarine's `curSubDepthY` (water
/// raycasts), a train's track speed (its body's mass is not in the truth dump).
#[derive(Resource, Debug, Default)]
pub struct DepthPins(pub HashMap<(String, u32), f32>);

/// Every `rsf.dumpveh`'s lines (after `veh `), for the world check.
#[derive(Resource, Debug, Default)]
pub struct Dumps(pub Vec<Vec<String>>);

/// `BUTTON` by name (the names the scenarios use).
fn button(name: &str) -> i32 {
    use rsf_vehicle::input::button::*;
    match name.to_ascii_uppercase().as_str() {
        "FORWARD" => FORWARD,
        "BACKWARD" => BACKWARD,
        "LEFT" => LEFT,
        "RIGHT" => RIGHT,
        "JUMP" => JUMP,
        "DUCK" => DUCK,
        "SPRINT" => SPRINT,
        "USE" => USE,
        "FIRE_PRIMARY" => FIRE_PRIMARY,
        "FIRE_SECONDARY" => FIRE_SECONDARY,
        "RELOAD" => RELOAD,
        "FIRE_THIRD" => FIRE_THIRD,
        _ => 0,
    }
}

/// `rsf.set <balloon> inflationLevel <0..1>`; `None`: not a field of `e` this knows.
pub fn set(world: &mut World, e: Entity, field: &str, value: &str) -> Option<bool> {
    let mut en = world.get_mut::<super::Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::Balloon && field == "inflationLevel")?;
    Some(value.parse().map(|v| en.0.balloon.inflation = v).is_ok())
}

pub fn run(world: &mut World, args: &[String], find: Find) -> Option<String> {
    let a = |i: usize| args.get(i).map_or("", String::as_str);
    Some(match a(0) {
        "rsf.input" => input(world, find(world, a(1)), a(2), a(3).parse().unwrap_or(0.0), a(4)).unwrap_or_else(|| format!("rsf.input: no player {}", a(1))),
        "rsf.fuel" => fuel(world, find(world, a(1)), a(2).parse().unwrap_or(0)).unwrap_or_else(|| format!("rsf.fuel: no fuel system {}", a(1))),
        "rsf.dumpveh" => format!("rsf.dumpveh {}", super::dump::dump(world)),
        // the breed table is rsf_vehicle::horse's
        "rsf.breeds" => format!("rsf.breeds {}", rsf_vehicle::horse::BREEDS),
        "rsf.torpedo" => torpedo(world, find(world, a(1)), a(2).parse().unwrap_or(1)).unwrap_or_else(|| format!("rsf.torpedo: no torpedo storage {}", a(1))),
        "rsf.collide" => collide(world, a(1), a(2), a(3), find).unwrap_or_else(|| format!("rsf.collide: no {} / {}", a(1), a(2))),
        "rsf.heli_impact" => match (tagged(world, a(1), find), a(2).parse().ok().map(f32::from_bits)) {
            (Some(h), Some(d)) => {
                crate::vehicle::heli_damage::delayed_impact_damage(world, h, d, a(3).parse().ok().map(f32::from_bits));
                format!("rsf.heli_impact {d}")
            }
            _ => format!("rsf.heli_impact: no {}", a(1)),
        },
        "rsf.pose" => pose(world, a(1), &args[2.min(args.len())..], find).unwrap_or_else(|| format!("rsf.pose: no {}", a(1))),
        _ => return super::train_scenario::run(world, args, find),
    })
}

/// The entity of prefab file `file` nearest `to` (net ids differ between ours and vanilla once
/// their spawn histories do; a per-frame pin keeps each hull nearest its own next pose).
fn nearest_of_prefab(world: &mut World, file: &str, to: crate::math::Vec3) -> Option<Entity> {
    let all: Vec<(u32, Entity, crate::math::Vec3)> =
        world.query::<(Entity, &Networkable, &crate::entity::Transform)>().iter(world).map(|(e, n, t)| (n.prefab_id, e, t.position)).collect();
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let is = |p: &crate::truth::PrefabInfo| p.path.rsplit('/').next().is_some_and(|f| f.eq_ignore_ascii_case(file));
    let d = |p: crate::math::Vec3| (p.x - to.x).powi(2) + (p.y - to.y).powi(2) + (p.z - to.z).powi(2);
    all.into_iter().filter(|a| prefabs.get(a.0).is_some_and(is)).min_by(|a, b| d(a.2).total_cmp(&d(b.2))).map(|a| a.1)
}

/// `rsf.pose <vehicle|prefab file~> <x> <y> <z> [yaw | rx ry rz]` (f32 bits; ours only): a world
/// check's pin of vanilla's rigid-body pose, where its physics cannot be reproduced (VEHICLES.md
/// § Not ported, RHIBs, restored cars' settle); `<file>~` poses the nearest entity of that prefab.
fn pose(world: &mut World, target: &str, a: &[String], find: Find) -> Option<String> {
    let b: Vec<f32> = a.iter().map(|s| s.parse::<u32>().ok().map(f32::from_bits)).collect::<Option<_>>()?;
    let &[x, y, z, ..] = &b[..] else { return None };
    let rot = match b[3..] {
        [yaw] => Some(crate::math::Vec3::new(0.0, yaw, 0.0)),
        [rx, ry, rz] => Some(crate::math::Vec3::new(rx, ry, rz)),
        _ => None,
    };
    let v = match target.strip_suffix('~') {
        Some(file) => nearest_of_prefab(world, file, crate::math::Vec3::new(x, y, z))?,
        None => tagged(world, target, find)?,
    };
    let mut tf = world.get_mut::<crate::entity::Transform>(v)?;
    tf.position = crate::math::Vec3::new(x, y, z);
    if let Some(rot) = rot {
        tf.rotation = rot;
    }
    crate::entity::colliders::move_colliders(world, v);
    Some("rsf.pose ok".into())
}

/// `<tag>+<offset>`: the tagged entity's net id plus the offset.
fn tagged(world: &World, s: &str, find: Find) -> Option<Entity> {
    let (tag, off) = s.split_once('+').unwrap_or((s, "0"));
    let id = world.get::<Networkable>(find(world, tag)?)?.id.0 + off.parse::<u64>().ok()?;
    world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).copied()
}

/// `rsf.collide <vehicle> <hit> <damage bits>`: a vanilla collision's damage (world check pin).
fn collide(world: &mut World, v: &str, hit: &str, bits: &str, find: Find) -> Option<String> {
    let (v, hit) = (tagged(world, v, find)?, tagged(world, hit, find)?);
    let damage = f32::from_bits(bits.parse().ok()?);
    crate::vehicle::collision_damage::do_collision_damage(world, v, hit, damage);
    Some(format!("rsf.collide {damage}"))
}

fn input(world: &mut World, p: Option<Entity>, buttons: &str, mouse_dx: f32, aim: &str) -> Option<String> {
    let p = p.filter(|&p| world.get::<Player>(p).is_some())?;
    let bits = buttons.split('|').filter(|n| *n != "-").fold(0, |b, n| b | button(n));
    let mut pl = world.get_mut::<Player>(p)?;
    pl.buttons = (bits, pl.buttons.0);
    pl.mouse_delta.x = mouse_dx;
    pl.mouse_delta.y = 0.0;
    pl.mouse_delta.z = 0.0;
    if let Some((x, y)) = aim.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))) {
        pl.aim_angles = crate::math::Vec3::new(x, y, 0.0);
    }
    let seat = world.get::<crate::vehicle::mount::Mounted>(p).map(|m| m.seat);
    crate::vehicle::player_server_input(world, p);
    let id = seat.and_then(|s| world.get::<Networkable>(s)).map_or(0, |n| n.id.0);
    Some(format!("rsf.input {bits} -> {id}"))
}

/// `rsf.fuel <vehicle> <n>`: `EntityFuelSystem.AddFuel(n)`; replies the tank's fuel total.
fn fuel(world: &mut World, v: Option<Entity>, amount: i32) -> Option<String> {
    super::add_fuel(world, v?, amount).map(|total| format!("rsf.fuel {total}"))
}

/// `rsf.torpedo <sub> <n>`: n straight torpedoes into `GetTorpedoContainer()`.
fn torpedo(world: &mut World, sub: Option<Entity>, amount: i32) -> Option<String> {
    let sub = sub?;
    let info = crate::vehicle::prefab(world, sub)?.clone();
    let storage = crate::vehicle::loot::child_storage(world, &info, sub, "torpedoStoragePrefab")?;
    let id = world.resource::<ItemDefinitions>().by_name("submarine.torpedo.straight")?.itemid;
    let mut c = world.get::<LootInventory>(storage)?.0.clone();
    let ok = crate::item_create::create(world, id, amount).is_some_and(|item| crate::loot::move_to(world, &mut c, item).is_none());
    world.entity_mut(storage).insert(LootInventory(c));
    Some(format!("rsf.torpedo {}", if ok { "True" } else { "False" }))
}

/// `rsf.give <storage> <part> <n> <slot>` into an `EngineStorage` (`MoveToContainer(inventory, slot)`;
/// the slot type filter is not checked). `None` when `e` is no engine storage.
pub fn give(world: &mut World, e: Entity, shortname: &str, amount: i32, slot: i32) -> Option<bool> {
    world.get::<super::storage::Loadout>(e)?;
    let id = world.resource::<ItemDefinitions>().by_name(shortname)?.itemid;
    let Some(mut item) = crate::item_create::create(world, id, amount) else { return Some(false) };
    item.position = slot;
    let mut c = world.get::<LootInventory>(e)?.0.clone();
    let ok = c.insert(item).is_ok();
    world.entity_mut(e).insert(LootInventory(c));
    Some(ok)
}

/// port: BaseVehicle.GetIdealMountPointFor — the free seat whose anchor is nearest a metre ahead
/// of the eyes (the last of equals); seat clipping is not checked.
#[crate::probe::hit]
fn ideal_seat(world: &mut World, v: Entity, player: Entity) -> Option<Entity> {
    let eyes = crate::entity::bounds::eyes_position(world, player);
    let fwd = crate::math::Vec3::forward_from_euler(world.get::<Player>(player)?.view_angles);
    let aim = rsf_physics::v3(eyes.x + fwd.x, eyes.y + fwd.y, eyes.z + fwd.z);
    let mut best = (None, f32::INFINITY);
    for s in super::car::seats(world, v) {
        if crate::vehicle::mount::mounted_on(world, s).is_some() {
            continue;
        }
        let d = crate::math::unity::distance_v(crate::vehicle::mount::anchor_position(world, s), aim);
        if d <= best.1 {
            best = (Some(s), d);
        }
    }
    best.0
}

/// `BaseVehicle.AttemptMount(player, false)` (the ideal free seat; a snowmobile's driver seat
/// first), `BaseMountable.MountPlayer(player)`, `LightToggle(player)`, `BasePlayer.EnsureDismounted` and
/// `MotorRowboat.EngineToggle(True|False)`, `AttackHelicopter.RPC_Open|CloseGunnerView(player)`,
/// `BatteringRam.SERVER_WantsAttack(player)`.
pub fn call(world: &mut World, e: Entity, method: &str, player: Option<Entity>, args: &[String]) -> bool {
    match (method, player) {
        ("EngineToggle", _) => super::boat_engine_toggle(world, e, args.first().is_some_and(|a| a.eq_ignore_ascii_case("true"))),
        ("AttemptMount", Some(p)) => {
            let seat = match crate::vehicle::snowmobile::seat(world, e, p) {
                Some(s) => s,
                // a DPV and an MLRS are ridden on themselves
                None => super::horse::saddle(world, e, crate::entity::player_flags::is_restrained(world, p)).unwrap_or_else(|| {
                    ideal_seat(world, e, p).or_else(|| {
                        let own = world.get::<super::Engine>(e).is_some_and(|en| en.0.kind == rsf_vehicle::Kind::Dpv) || world.get::<crate::vehicle::mlrs::Mlrs>(e).is_some();
                        (own && crate::vehicle::mount::mounted_on(world, e).is_none()).then_some(e)
                    })
                }),
            };
            if let Some(s) = seat {
                let anchor = crate::vehicle::mount::anchor_position(world, s).into();
                crate::vehicle::mount::mount_player(world, p, s, anchor);
            }
            true
        }
        ("MountPlayer", Some(p)) => {
            let anchor = crate::vehicle::mount::anchor_position(world, e).into();
            crate::vehicle::mount::mount_player(world, p, e, anchor);
            true
        }
        ("RPC_OpenGunnerView" | "RPC_CloseGunnerView", Some(p)) => {
            super::attack::gunner_view(world, e, p, method == "RPC_OpenGunnerView");
            true
        }
        ("AdminFixUp", _) => {
            crate::vehicle::mlrs::fire::admin_fix_up(world, e);
            true
        }
        ("Fire", Some(p)) if world.get::<crate::vehicle::mlrs::Mlrs>(e).is_some() => {
            crate::vehicle::mlrs::fire::fire(world, e, p);
            true
        }
        ("SERVER_WantsAttack", Some(p)) => {
            crate::vehicle::siege::wants_attack(world, p, e);
            true
        }
        ("LightToggle", Some(p)) => {
            super::light_toggle(world, e, p);
            true
        }
        ("EnsureDismounted", _) if world.get::<Player>(e).is_some() => {
            crate::vehicle::mount::ensure_dismounted(world, e);
            true
        }
        ("RPC_WantsUncouple" | "RPC_Open", _) => super::train_scenario::call(world, e, method, args),
        _ => false,
    }
}
