//! Vanilla's farming, engine-free: growables (qualities, growth stages, health and yield, genes and
//! crossbreeding, harvest) and planters (soil water, fertilizer, time caches). A [`model::Farm`]
//! holds the entities by net id with the clock, Random and convars; engine reads go through
//! [`model::Env`]; the host (the server) owns entities, timers, items and the network and applies
//! the [`model::Effect`]s. Checked against trace-oracle vectors: `task vectors`
//! (docs/net/PROBES.md § Vectors, docs/server/FARMING.md).

pub mod cache;
pub mod climate;
pub mod climate_state;
pub mod curve;
pub mod exposure;
pub mod genes;
pub mod growth;
pub mod harvest;
pub mod hooks;
pub mod lifecycle;
pub mod math;
pub mod model;
pub mod planter;
pub mod props;
pub mod quality;
pub mod rng;
pub mod trace;
pub mod vector;
pub mod weather_preset;
