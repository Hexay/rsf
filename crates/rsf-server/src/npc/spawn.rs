//! The recording's NPCs (rsf.pins `npcs`) placed at startup with vanilla's uids, each as its first
//! snapshot showed it — `NPCPlayer.ServerInit`'s loadout (`EquipLoadout` rolls with
//! `UnityEngine.Random`) and held entities included — before anything else takes a net id.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{BasePlayer, Entity as ProtoEntity};

use super::{Npc, decode};
use crate::children::SpawnedBy;
use crate::combat::hurt::Combat;
use crate::entity::groups::Groups;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIds, NetIndex, Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;

/// Startup, after the pinned world reserved its uids: every pinned NPC, then its children.
pub fn init(world: &mut World) {
    let Some(pins) = world.get_resource::<SpawnPins>().map(|p| p.npcs.clone()) else {
        return;
    };
    let uid_base = world.get_resource::<SpawnPins>().and_then(|p| p.uid_base);
    let last = world.resource::<NetIds>().last();
    let mut placed = 0;
    for p in &pins {
        let Some(msg) = decode(&p.snapshot) else {
            tracing::warn!("pins: npc {} snapshot undecodable", p.uid);
            continue;
        };
        if world.resource::<NetIndex>().0.contains_key(&NetId(p.uid)) {
            tracing::warn!("pins: npc uid {} is taken; not placed", p.uid);
            continue;
        }
        let parent = (p.parent != 0).then(|| world.resource::<NetIndex>().0.get(&NetId(p.parent)).copied());
        if parent == Some(None) {
            continue;
        }
        spawn(world, p.uid, p.prefab, msg, parent.flatten());
        placed += 1;
    }
    // An NPC first seen late in the window carries uids vanilla gave out after its start.
    if uid_base.is_some() {
        world.resource_mut::<NetIds>().rewind(last);
    }
    if !pins.is_empty() {
        tracing::info!("pins: {placed}/{} npcs and their children placed", pins.len());
    }
}

/// A saved NPC (shopkeepers, mission providers) restored by `entity::saved`: its saved health, and
/// a root one's capsule as [`spawned`]'s (the load's `add_colliders` ran before the [`Npc`] mark).
pub fn restored(world: &mut World, e: Entity) {
    let (health, dead) = world
        .get::<Restored>(e)
        .and_then(|r| r.0.base_combat.as_deref())
        .map_or((0.0, false), |c| (c.health, c.state != 0));
    world.entity_mut(e).insert((Npc, Combat { health, dead, last_notify_frame: 0 }));
    let root = world.get::<Restored>(e).is_some_and(|r| r.0.parent.as_deref().is_none_or(|p| p.uid.0 == 0));
    if root && world.get::<crate::entity::colliders::EntityColliders>(e).is_none() {
        crate::entity::colliders::rebuild_colliders(world, e);
    }
    let timers = world
        .get::<crate::persist::disk::DiskOnly>(e)
        .and_then(|d| d.0.base_player.as_deref())
        .map(|bp| crate::persist::player_disk::LoadedTimers::of(world, bp));
    if let Some(t) = timers {
        world.entity_mut(e).insert(t);
    }
    // TODO the capsule: `entity::saved::spawn` adds colliders before the `Npc` mark, so a restored
    // NPC has none (vanilla's ServerInit enables it).
}

/// port: BasePlayer.StartHealth — `Random.Range(50, 60)`; HumanNPC, ScarecrowNPC and BasePet
/// override it with the prefab's `startHealth`.
#[crate::probe::hit]
fn start_health(world: &mut World, e: Entity) -> f32 {
    let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    let Some(p) = world.resource::<crate::truth::Prefabs>().get(prefab) else { return 0.0 };
    if p.is("BasePlayer") && !["HumanNPC", "ScarecrowNPC", "BasePet"].iter().any(|t| p.is(t)) {
        return crate::rand::range(world, "BasePlayer.StartHealth", 50.0, 60.0);
    }
    p.start_health.unwrap_or_default()
}

/// port: BasePlayer.ServerInit's `EnablePlayerCollider` for a freshly spawned NPC (spawn groups,
/// scenarios): marked an [`Npc`] so `colliders::add_colliders` gives the capsule (the prefab bakes
/// none), at the prefab's `startHealth` (`combat::hurt::server_init` skips players); never on
/// disk (HumanNPC/ScarecrowNPC unsaved).
#[crate::probe::hit]
pub fn spawned(world: &mut World, e: Entity) {
    if world.get::<Combat>(e).is_none() {
        let health = start_health(world, e);
        world.entity_mut(e).insert(Combat { health, dead: false, last_notify_frame: 0 });
        crate::combat::hurt::set_health(world, e, health);
    }
    world.entity_mut(e).insert(Npc);
    if !crate::plugins::player_hooks::player_collider_enable(world, e) && world.get::<crate::entity::colliders::EntityColliders>(e).is_none() {
        crate::entity::colliders::add_colliders(world, e);
    }
}

/// port: BasePlayer.Save for a viewer that is not its owner, from its disk record: name, userid,
/// belt and wear (no main), model state, no skin overrides; `mortarCooldown` is stamped per send
/// (`npc::save`). Metabolism, life stories, modifiers and the crafter are owner or disk only.
#[crate::probe::hit]
pub fn network_player(e: &mut ProtoEntity) {
    let Some(disk) = e.base_player.take() else { return };
    let inventory = disk.inventory.map(|mut i| {
        i.inv_main = None;
        i
    });
    e.base_player = Some(Box::new(BasePlayer {
        name: disk.name,
        userid: disk.userid,
        inventory,
        model_state: disk.model_state,
        player_flags: disk.player_flags,
        held_entity: disk.held_entity,
        skin_col: -1.0,
        skin_tex: -1.0,
        skin_mesh: -1.0,
        respawn_id: Some(String::new()),
        ..Default::default()
    }));
}

/// One NPC (`parent` None) or child: networked as `msg`, in its group (a child in its NPC's).
pub fn spawn(world: &mut World, uid: u64, prefab: u32, mut msg: ProtoEntity, parent: Option<Entity>) {
    let id = NetId(uid);
    {
        let mut ids = world.resource_mut::<NetIds>();
        ids.register(id);
        crate::persist::load::register_uids(&mut ids, &msg);
    }
    let b = msg.base_entity.as_deref().cloned().unwrap_or_default();
    let tf = Transform { position: Vec3::from_proto(&b.pos), rotation: Vec3::from_proto(&b.rot) };
    let group = match parent {
        Some(p) => world.get::<Networkable>(p).and_then(|n| n.group),
        None => msg.base_networkable.as_deref().map(|n| n.group),
    };
    let health = msg.base_combat.as_deref().map(|c| (c.health, c.state != 0));
    msg.created_this_frame = false;
    let net = Networkable { id, prefab_id: prefab, group, creation_frame: 0 };
    // Item.SetParent into an NPC's inventory forbids its held entities' saving (NPCs never save).
    let forbidden = parent.is_some_and(|p| !crate::persist::held_saving::saves(world, p));
    let mut ent = if forbidden {
        use crate::persist::{held_saving::SaveForbidden, save_list::Unsaved};
        world.spawn((net, tf, Restored(msg), Unsaved, SaveForbidden))
    } else {
        world.spawn((net, tf, Restored(msg)))
    };
    match parent {
        Some(p) => {
            ent.insert(SpawnedBy(p));
        }
        None => {
            let (health, dead) = health.unwrap_or((0.0, false));
            ent.insert((Npc, Combat { health, dead, last_notify_frame: 0 }));
        }
    }
    let e = ent.id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    if let Some(g) = group {
        world.resource_mut::<Groups>().join(g, id);
    }
    if parent.is_none() {
        crate::entity::colliders::add_colliders(world, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::colliders::{EntityColliders, PlayerShape};
    use crate::persist::save_list::SaveList;
    use crate::truth::{PrefabInfo, Prefabs};

    #[test]
    fn a_spawned_npc_is_an_npc_with_a_standing_capsule_and_never_saves() {
        let mut world = World::new();
        world.insert_resource(crate::physics::Physics::empty());
        world.init_resource::<SaveList>();
        let chain = ["ScientistNPC", "HumanNPC", "NPCPlayer", "BasePlayer"].map(String::from).to_vec();
        world.insert_resource(Prefabs::new([PrefabInfo { id: 7, chain, start_health: Some(150.0), ..Default::default() }]));
        let net = Networkable { id: NetId(40), prefab_id: 7, group: None, creation_frame: 0 };
        let tf = Transform { position: Vec3::new(1.0, 2.0, 3.0), rotation: Vec3::ZERO };
        let e = world.spawn((net, tf)).id();
        spawned(&mut world, e);
        assert!(world.get::<Npc>(e).is_some());
        assert!(world.get::<Combat>(e).is_some_and(|c| c.health == 150.0 && !c.dead));
        assert_eq!(world.get::<EntityColliders>(e).map(|c| c.0.len()), Some(1));
        assert_eq!(world.get::<PlayerShape>(e), Some(&PlayerShape::Standing));
        assert!(!world.resource::<SaveList>().contains(e), "HumanNPC never reaches persist::disk");
        spawned(&mut world, e);
        assert_eq!(world.get::<EntityColliders>(e).map(|c| c.0.len()), Some(1), "one capsule");
    }
}
