//! `StabilityEntity` stability: socket links between building blocks, the support each gets
//! through them, the per-frame check queues, and collapse. Design, data model and the hooks the
//! placement code calls: docs/server/STABILITY.md.

pub mod check;
pub mod convars;
pub mod defs;
pub mod fixture;
pub mod links;
mod near;
pub mod entity_link_port;
pub mod queue;
pub mod socket;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, StabilityEntity as ProtoStability};

pub use check::Stability;
pub use convars::StabilityConvars;
pub use defs::{BlockDef, BlockDefs};
pub use links::{Links, LoadingSave, refresh_entity_links};
pub use queue::{StabilityQueues, cycle, update_surrounding_entities, update_surroundings_on_destroy};

use crate::entity::Networkable;
use crate::entity::save::SaveInfo;
use crate::entity::save_chain::SaveLink;
use crate::entity::saved::Restored;

/// port: StabilityEntity.ServerInit — `InitEntityLinks` (BaseEntity.InitShared) for any socketed
/// prefab; for a stability entity its state, restored from the save record while one loads
/// (StabilityEntity.Load), else a first check queued (`UpdateStability`). No-op for other
/// prefabs without sockets. Called by `lifecycle::server_init`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else {
        return;
    };
    let Some(def) = world
        .get_resource::<BlockDefs>()
        .and_then(|d| d.get(prefab).cloned())
    else {
        return;
    };
    world.get_resource_or_init::<StabilityQueues>();
    if !def.sockets.is_empty() {
        let links = Links { reach: links::reach_of(world, e), ..Links::new(def.clone()) };
        world.entity_mut(e).insert(links);
    }
    if !def.stability {
        return;
    }
    let mut s = Stability::new(def.grounded);
    let loading = world.contains_resource::<LoadingSave>();
    if loading
        && let Some(saved) = world
            .get::<Restored>(e)
            .and_then(|r| r.0.stability_entity.as_deref())
    {
        load(&mut s, saved);
    }
    world.entity_mut(e).insert(s);
    if !loading {
        check::update_stability(world, e, 0);
    }
}

/// port: StabilityEntity.Load — non-positive values reset to 0 and `int.MaxValue`.
#[crate::probe::hit]
fn load(s: &mut Stability, saved: &ProtoStability) {
    s.cached_stability = saved.stability.max(0.0);
    s.cached_distance_from_ground = if saved.distance_from_ground <= 0 {
        i32::MAX
    } else {
        saved.distance_from_ground
    };
}

/// port: SaveRestore.InitializeEntityLinks — after a save loaded,
/// every socketed entity relinks and every stability entity builds its supports, in net id order.
/// `only`: just these entities (records loaded into a running world, `persist::load::spawn_records`).
/// port: SaveRestore.InitializeEntitySupports
#[crate::probe::hit]
pub fn init_restored(world: &mut World, only: Option<&[Entity]>) {
    let mut es: Vec<(u64, Entity)> = world
        .query_filtered::<(Entity, &Networkable), With<Links>>()
        .iter(world)
        .filter(|(e, _)| only.is_none_or(|o| o.contains(e)))
        .map(|(e, n)| (n.id.0, e))
        .collect();
    es.sort_unstable();
    let near = near::Near::of(world);
    for &(_, e) in &es {
        refresh_entity_links(world, e, Some(&near));
    }
    if !world
        .resource::<crate::config::ServerConfig>()
        .stability
        .enabled
    {
        return;
    }
    for &(_, e) in &es {
        if world.get::<Stability>(e).is_some() {
            check::initialize_supports(world, e);
        }
    }
}

/// port: StabilityEntity.Save — `stabilityEntity {stability, distanceFromGround}`, network and disk.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    crate::entity::save_chain::base(world, e, info, msg, "StabilityEntity");
    if let Some(s) = world.get::<Stability>(e) {
        msg.stability_entity = Some(Box::new(ProtoStability {
            stability: s.cached_stability,
            distance_from_ground: s.cached_distance_from_ground,
        }));
    }
}

crate::probe::inventory::submit! { SaveLink { class: "StabilityEntity", run: save } }

/// `stability.refresh_stability` (`admin::COMMANDS`).
pub fn refresh_stability_command(world: &mut World, _: &crate::console::Arg) -> String {
    refresh_stability(world);
    String::new()
}

/// port: ConVar.Stability.refresh_stability — queue a check of every stability entity.
#[crate::probe::hit]
pub fn refresh_stability(world: &mut World) {
    let mut es: Vec<(u64, Entity)> = world
        .query_filtered::<(Entity, &Networkable), With<Stability>>()
        .iter(world)
        .map(|(e, n)| (n.id.0, e))
        .collect();
    es.sort_unstable();
    for (_, e) in es {
        check::update_stability(world, e, 0);
    }
}
