//! A player's death: `BasePlayer.OnDied` (corpse, stripped inventory, the death log and life
//! story, `SendRespawnOptions` + `SendDeathInformation`) and `PlayerBelt.DropActive`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{PlayerLifeStory, PlayerLifeStoryDeathInfo};

use super::hit::HitInfo;
use super::state::{DeathBlow, state};
use super::{damage, wounded};
use crate::entity::bounds::position;
use crate::entity::held::Held;
use crate::entity::inventory::PlayerInventory;
use crate::entity::life_story::add_life_stat;
use crate::entity::player::Player;
use crate::entity::player_held::try_get_active_shield;
use crate::entity::player_inv_events::on_clothing_changed;
use crate::entity::{Networkable, network, rpc, world_item};
use crate::item::moves::{BELT, WEAR};
use crate::truth::{Prefabs, StringPool};

/// BasePlayer.Die's `DropActive` throw: its two draws (stream keyed `PlayerBelt.DropActive`, kept
/// for pins) through `death_throw`.
pub fn drop_active_velocity(world: &mut World) -> rsf_physics::Vec3 {
    // TODO: vanilla draws these among the corpse's (PHYSICS.md § Dropped bodies).
    let x = crate::rand::range(world, "PlayerBelt.DropActive", -2.0, 2.0);
    let z = crate::rand::range(world, "PlayerBelt.DropActive", -2.0, 2.0);
    crate::item_physics::velocity::death_throw(x, z)
}

/// `Item.Drop` of `uid` in the player's `container`; `false`: not there.
fn drop_item(world: &mut World, e: Entity, (container, uid): (usize, u64), position: rsf_physics::Vec3, velocity: rsf_physics::Vec3) -> bool {
    let taken = world.get_mut::<PlayerInventory>(e).and_then(|mut inv| {
        let c = &mut inv.containers.0[container];
        let slot = c.items[c.find(uid)?].position;
        Some((c.remove(uid)?, slot))
    });
    let Some((item, slot)) = taken else { return false };
    world_item::drop_held(world, item, (e, slot), position.into(), velocity);
    true
}

/// port: PlayerBelt.DropActive — the shield in use, then the active item, dropped at `position` moving
/// at `velocity` (a thrown boomerang is only used up); `svActiveItemID` cleared.
#[crate::probe::hit]
pub fn drop_active(world: &mut World, e: Entity, position: rsf_physics::Vec3, velocity: rsf_physics::Vec3) {
    let shield = try_get_active_shield(world, e).and_then(|s| world.get::<Held>(s)).map(|h| h.item_uid);
    if shield.is_some_and(|uid| drop_item(world, e, (WEAR, uid), position, velocity)) {
        on_clothing_changed(world, e);
    }
    let Some(uid) = world
        .get::<PlayerInventory>(e)
        .and_then(|i| i.active().map(|item| item.uid))
    else {
        return;
    };
    if crate::weapons::boomerang::drop_active(world, e) || crate::plugins::interact_hooks::player_drop_active_item(world, e, uid) {
        return;
    }
    if !drop_item(world, e, (BELT, uid), position, velocity) {
        return;
    }
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(e) {
        inv.active_item = 0;
    }
    world.entity_mut(e).insert(crate::entity::NetworkDirty);
}

/// port: BasePlayer.LifeStoryLogDeath — `deathInfo` from the death blow (attacker, its distance,
/// the weapon's short prefab name, the bone), else the last attacker within 60 s; on top of the
/// `SetOverrideDeathBlow` one, which only a player with a life story uses up.
#[crate::probe::hit]
fn death_info(
    world: &mut World,
    e: Entity,
    blow: Option<DeathBlow>,
    last: usize,
) -> PlayerLifeStoryDeathInfo {
    let logged = world.get::<Player>(e).is_some_and(|p| p.life_story.is_some());
    let mut d = logged.then(|| state(world, e).override_death_info.take()).flatten().unwrap_or_default();
    d.last_damage_type = last as i32;
    let world: &World = world;
    let attacker = |d: &mut PlayerLifeStoryDeathInfo, a: Entity| super::attacker_info::attacker_info(world, a, d);
    match blow {
        Some(b) => {
            if let Some(a) = b.initiator.filter(|a| world.get_entity(*a).is_ok()) {
                attacker(&mut d, a);
                if let Some(q) = position(world, a) {
                    d.attacker_distance = crate::entity::bounds::distance(world, e, q);
                }
            }
            if let Some(w) = b.weapon_prefab {
                d.inflictor_name = Some(super::attacker_info::short_prefab_name(world, w));
            }
            let bone = world.resource::<StringPool>().name(b.hit_bone).to_owned();
            d.hit_bone = Some(if b.hit_bone != 0 { bone } else { String::new() });
        }
        None => {
            if super::hurt::seconds_since_attacked(world, e) <= 60.0
                && let (Some(a), _) = super::hurt::last_hit(world, e)
            {
                attacker(&mut d, a);
            }
        }
    }
    d
}

/// port: BasePlayer.OnDied — dismounted first; no triggers, teams, game modes, backpacks (TODO
/// `DropBackpackOnDeath`) or spectating; the craft queue is cancelled (refunds to main, so the
/// corpse gets them): the corpse takes the inventory,
/// the rest is stripped, the console line, the death snapshot, the death marker, the life
/// story's end, then
/// `SendRespawnOptions` and `SendDeathInformation` (`OnDied`).
#[crate::probe::port(this = e)]
pub fn on_died(world: &mut World, e: Entity, info: Option<&HitInfo>) {
    let flags_on_death = world.get::<Player>(e).map_or(0, |p| p.flags);
    crate::vehicle::mount::ensure_dismounted(world, e);
    crate::entity::player::end_sleeping(world, e);
    crate::loot::panel::clear(world, e);
    add_life_stat(world, e, "deaths", 1);
    crate::parent::trigger::remove_from_triggers(world, e);
    crate::deployable::traps::trigger::remove_from_triggers(world, e);
    crate::entity::colliders::remove_colliders(world, e);
    let was_wounded = flags_on_death & wounded::WOUNDED != 0;
    wounded::stop_wounded(world, e);
    crate::craft::crafter::cancel_all(world, e);
    let threw = super::corpse::spawn_throws(world, e);
    super::corpse::create(world, e, flags_on_death, info);
    if threw {
        // The exception ends OnDied here: dead, nothing else sent (s38, y = 1e30).
        return;
    }
    strip(world, e);
    let (_, last_damage) = super::hurt::last_hit(world, e);
    let cached = state(world, e).cached_non_suicide_hit.take();
    let recached = was_wounded && last_damage == damage::SUICIDE && cached.is_some();
    let blow = if recached { cached } else { DeathBlow::from(world, info) };
    // the recached blow's `lastDamage = info.damageTypes.GetMajorityDamageType()` (a terrain kill's: Suicide still)
    let last_damage = match info.filter(|_| recached) {
        Some(i) => {
            let t = i.damage_types.majority();
            state(world, e).last_damage = t;
            t
        }
        None => last_damage,
    };
    // vanilla's `stats.Add("death_fall", 1)` is Stats.Steam only: no life-story stat
    let initiator = info.and_then(|i| i.initiator);
    if initiator == Some(e) && last_damage == damage::SUICIDE {
        add_life_stat(world, e, "death_suicide", 1);
    }
    let killer = initiator.filter(|&a| a != e && world.get::<Player>(a).is_some());
    if let Some(k) = killer {
        add_life_stat(world, k, "kill_player", 1);
    }
    if let Some(k) = killer {
        crate::entity::player_life::life_story_kill(world, k, e);
    }
    // Gotcha: a suicide's initiator is the victim — vanilla's SetSeen(self, self) adds a self entry.
    if let Some(k) = initiator.filter(|&a| world.get::<Player>(a).is_some()) {
        crate::notify::contacts::killed_by(world, e, k);
    }
    let line = death_line(world, e, info, last_damage);
    rpc::raw_command(world, e, &format!("echo {line}"));
    crate::npc::talking::end_active_conversation(world, e);
    network::send_network_update_immediate(world, e);
    let d = death_info(world, e, blow, last_damage);
    if let Some(at) = position(world, e) {
        super::death_marker::log_death_marker(world, e, at);
    }
    life_story_end(world, e, d);
    if world.get::<Player>(e).is_some_and(|p| p.owner.is_none()) {
        // A sleeper's death: `Invoke(KillMessage, 0f)` (persist::sleeper).
        crate::entity::invoke_lockstep::invoke(world, e, crate::entity::invoke::Invoke::KillMessage, 0.0);
        return;
    }
    crate::entity::loading::send_respawn_options(world, e);
    send_death_information(world, e);
}

/// port: PlayerInventory.Strip — what the corpse did not take is removed (held entities
/// killed, `ItemModEntity.OnRemove`).
#[crate::probe::hit]
fn strip(world: &mut World, e: Entity) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(e) else {
        return;
    };
    let mut removed = Vec::new();
    // ItemContainer.Clear returns early (no MarkDirty) when empty.
    for c in inv.containers.0.iter_mut().filter(|c| !c.items.is_empty()) {
        removed.append(&mut c.items);
        c.dirty = true;
    }
    inv.active_item = 0;
    for item in &removed {
        crate::building::pay::remove_item(world, item);
    }
    crate::item::removes::do_removes(world);
}

/// The "You died: …" line `ConsoleMessage` sends (`echo` + the text, unquoted by BuildCommand).
fn death_line(world: &World, e: Entity, info: Option<&HitInfo>, last: usize) -> String {
    let name = |t: usize| crate::truth::fields::damage_type_name(t).to_owned();
    match info {
        None => format!("You died: {}", name(last)),
        Some(i) => match i.initiator.filter(|a| world.get_entity(*a).is_ok()) {
            Some(a) if a == e => format!("You died: killed by {}", name(last)),
            Some(a) => match world.get::<Player>(a) {
                Some(p) => format!("You died: killed by {} ({})", p.name, p.userid),
                None => format!("You died: killed by {}", categorize(world, a)),
            },
            None => match world.get::<super::npc_hits::NpcKiller>(e) {
                Some(k) => format!("You died: killed by {}", k.0),
                None if last == damage::FALL => "You died: killed by fall".to_owned(),
                None => format!("You died: {}", name(i.damage_types.majority())),
            },
        },
    }
}

/// The `Categorize()` overrides by class; anything else is `BaseEntity`'s "entity".
const CATEGORIES: &[(&str, &str)] = &[
    ("PlayerCorpse", "playercorpse"),
    ("BaseCorpse", "corpse"),
    ("BasePlayer", "player"),
    ("BuildingBlock", "building"),
    ("CarvablePumpkin", "sign"),
    ("PhotoFrame", "sign"),
    ("Signage", "sign"),
    ("DebrisEntity", "debris"),
    ("GingerbreadNPC", "Gingerbread"),
    ("GunTrap", "GunTrap"),
    ("ScarecrowNPC", "Scarecrow"),
    ("Zombie", "Zombie"),
    ("SimpleShark", "Shark"),
    ("PolarBear", "Polarbear"),
    ("Bear", "Bear"),
    ("Boar", "Boar"),
    ("Chicken", "Chicken"),
    ("Cow", "Cow"),
    ("Crocodile", "Crocodile"),
    ("Panther", "Panther"),
    ("ScientistNPC2", "Scientist2"),
    ("Sheep", "Sheep"),
    ("Stag", "Stag"),
    ("Tiger", "Tiger"),
    ("Wolf2", "Wolf"),
];

pub(crate) fn categorize(world: &World, e: Entity) -> String {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map_or("entity", |p| category(&p.chain))
        .to_owned()
}

/// port: BaseEntity.Categorize — the most derived override in a type chain.
#[crate::probe::hit]
pub fn category(chain: &[String]) -> &'static str {
    chain
        .iter()
        .find_map(|t| CATEGORIES.iter().find(|(c, _)| c == t).map(|(_, s)| *s))
        .unwrap_or("entity")
}

/// port: BasePlayer.LifeStoryEnd — the ended life stored for the user (`AddLifeStory`) and kept
/// as `previousLifeStory` for the respawn screen; `lifeStory` cleared. `timeDied` Epoch seconds.
#[crate::probe::hit]
fn life_story_end(world: &mut World, e: Entity, death: PlayerLifeStoryDeathInfo) {
    let Some(story) = world
        .get_mut::<Player>(e)
        .and_then(|mut p| p.life_story.take())
    else {
        return;
    };
    let life = PlayerLifeStory {
        time_died: crate::persist::epoch_now(world),
        death_info: Some(Box::new(death)),
        ..crate::persist::player_disk::life_story_proto(world, &story)
    };
    if let Some(userid) = world.get::<Player>(e).map(|p| p.userid) {
        super::persistence::add_life_story(world, userid, life.clone());
    }
    state(world, e).previous_life = Some(life);
}

/// port: BasePlayer.SendDeathInformation — RPC `OnDied` to the player.
#[crate::probe::hit]
fn send_death_information(world: &mut World, e: Entity) {
    let (Some(conn), Some(id)) = (
        world.get::<Player>(e).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let name = world.resource::<StringPool>().get("OnDied");
    rpc::client_rpc(
        &mut world.resource_mut::<crate::net::Outbox>(),
        conn,
        id,
        name,
        Vec::new(),
    );
}
