//! `GrowableEntity` as a seed spawns it: state Seed, 10 health, genes. No growth: the quality
//! model (`CalculateQualities`: TOD light, climate temperature, biome water, splat ground over
//! `PlantProperties` curves) and `RunUpdate` are not ported, so the quality fields stay 0.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, GrowableEntity as ProtoGrowable};

use crate::sim::SimRng;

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
fn set_gene(storage: i32, slot: i32, value: i32) -> i32 {
    let shift = slot * 5;
    (storage & !(31 << shift)) | (value << shift)
}

/// port: GrowableGenes.GenerateRandom — six slots, previous = current (`firstSet`).
// TODO: the weights are `PlantProperties.Genes` (base + per-slot), not baked; uniform here.
pub fn generate_random(rng: &mut SimRng) -> i32 {
    (0..6).fold(0, |g, slot| {
        set_gene(g, slot, rng.range_int(0, GENE_TYPES))
    })
}

/// port: GrowableGeneEncoding.DecodeIntToGenes (+ previous): an item's instance data.
pub fn from_instance_data(data_int: i32) -> Growable {
    Growable {
        state: STATE_SEED,
        genes: data_int,
        previous_genes: data_int,
    }
}

/// port: GrowableEntity.ServerInit (the state part) — Seed, random genes.
pub fn server_init(world: &mut World) -> Growable {
    let genes = generate_random(&mut world.resource_mut::<SimRng>());
    Growable {
        state: STATE_SEED,
        genes,
        previous_genes: genes,
    }
}

/// port: GrowableEntity.Save (network branch) — no age, yield or qualities yet.
pub fn save_growable(g: &Growable, msg: &mut ProtoEntity) {
    msg.growable_entity = Some(Box::new(ProtoGrowable {
        state: g.state,
        genes: g.genes,
        previous_genes: g.previous_genes,
        ..Default::default()
    }));
}
