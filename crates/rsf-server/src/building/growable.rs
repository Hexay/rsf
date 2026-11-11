//! `GrowableEntity` as a seed spawns it: state Seed, 10 health, genes. No growth: the quality
//! model (`CalculateQualities`: TOD light, climate temperature, biome water, splat ground over
//! `PlantProperties` curves) and `RunUpdate` are not ported, so the quality fields stay 0.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, GrowableEntity as ProtoGrowable};

use crate::rand::{self, Draw};

const GENERATE_RANDOM: &str = "GrowableGenes.GenerateRandom";

/// `PlantProperties.State.Seed`.
pub const STATE_SEED: i32 = 0;
/// `GrowableEntity.ServerInit`: `base.health = 10f`.
pub const SEED_HEALTH: f32 = 10.0;
/// `GrowableGenetics.GeneType` values (Empty..Hardiness).
const GENE_TYPES: i32 = 5;

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Growable {
    pub state: i32,
    /// `GrowableGeneEncoding.EncodeGenesToInt` / `EncodePreviousGenesToInt`.
    pub genes: i32,
    pub previous_genes: i32,
}

/// port: GrowableGeneEncoding.Set — five bits per slot.
#[crate::probe::hit]
fn set_gene(storage: i32, slot: i32, value: i32) -> i32 {
    let shift = slot * 5;
    (storage & !(31 << shift)) | (value << shift)
}

/// port: GrowableGenes.GenerateRandom — six slots, previous = current (`firstSet`).
// TODO: the weights are `PlantProperties.Genes` (base + per-slot), not baked; uniform here.
#[crate::probe::hit]
pub fn generate_random(rng: &mut impl Draw) -> i32 {
    (0..6).fold(0, |g, slot| set_gene(g, slot, rng.range_int(0, GENE_TYPES)))
}

/// port: GrowableGeneEncoding.DecodeIntToGenes (+ previous): an item's instance data.
#[crate::probe::hit]
pub fn from_instance_data(data_int: i32) -> Growable {
    Growable {
        state: STATE_SEED,
        genes: data_int,
        previous_genes: data_int,
    }
}

/// port: GrowableEntity.ServerInit (the state part) — Seed, random genes.
#[crate::probe::hit]
pub fn server_init(world: &mut World) -> Growable {
    let mut rng = rand::take(world, GENERATE_RANDOM);
    let genes = generate_random(&mut rng);
    rand::put(world, GENERATE_RANDOM, rng);
    Growable {
        state: STATE_SEED,
        genes,
        previous_genes: genes,
    }
}

/// `RPC_RequestQualityUpdate`.
pub const RPC_REQUEST_QUALITY_UPDATE: u32 = 232_075_937;

/// port: GrowableEntity.RPC_RequestQualityUpdate — `MaxDistance(3)`; `RPC_ReceiveQualityUpdate`
/// to the asker with the qualities (0: not modelled). `false` when the target is no growable.
#[crate::probe::hit]
pub fn request_quality_update(world: &mut World, player: Entity, target: Entity) -> bool {
    if world.get::<Growable>(target).is_none() {
        return false;
    }
    if !crate::entity::guards::max_distance(world, target, player, 3.0) {
        return true;
    }
    let (Some(conn), Some(id)) = (
        world
            .get::<crate::entity::player::Player>(player)
            .and_then(|p| p.owner),
        world
            .get::<crate::entity::Networkable>(target)
            .map(|n| n.id),
    ) else {
        return true;
    };
    let name = world
        .resource::<crate::truth::StringPool>()
        .get("RPC_ReceiveQualityUpdate");
    let args = rsf_proto::Message::to_bytes(&ProtoGrowable::default()).unwrap_or_default();
    crate::entity::rpc::client_rpc(
        &mut world.resource_mut::<crate::net::Outbox>(),
        conn,
        id,
        name,
        args,
    );
    true
}

/// port: GrowableEntity.Save (network branch) — no age, yield or qualities yet.
#[crate::probe::hit]
pub fn save_growable(g: &Growable, msg: &mut ProtoEntity) {
    msg.growable_entity = Some(Box::new(ProtoGrowable {
        state: g.state,
        genes: g.genes,
        previous_genes: g.previous_genes,
        ..Default::default()
    }));
}
