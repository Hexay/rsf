//! Vanilla's IO entity logic (electricity), engine-free: an [`graph::Io`] holds the entities by net
//! id, the static process queues, clocks and convars; the ported methods mirror vanilla's
//! (`/// port: Type.Method`), virtual calls dispatch by [`kind::Kind`] (`virt`). The host (the
//! server) owns entities, timers, the network and saves; it calls in and applies the flags and
//! invokes left on the nodes. Checked against trace-oracle vectors: `task vectors`
//! (docs/net/PROBES.md § Vectors).

pub mod base;
pub mod battery;
pub mod conn;
pub mod dividers;
pub mod doors;
pub mod gates;
pub mod graph;
pub mod kind;
pub mod lights;
pub mod rng;
pub mod switches;
pub mod trace;
pub mod vector;
pub mod virt;
