//! A from-scratch server for Facepunch's Rust. One synchronous sim thread owns the bevy_ecs
//! `World` and runs named fixed-rate schedules; tokio runs the RakNet driver; channels connect
//! them. Design, port ledger convention and results: docs/server/SERVER.md.
//!
//! Layers: `net` (transport bridge) → `conn` (connection lifecycle, ports of `ServerMgr`,
//! `ConnectionAuth`) → `entity` (networkables, visibility, players) → `world` (the loaded map).
//! `sim` assembles the World and schedules; `runtime` wires threads and channels.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod config;
pub mod conn;
pub mod entity;
pub mod item;
pub mod math;
pub mod net;
pub mod runtime;
pub mod schedule;
pub mod sim;
pub mod testing;
pub mod truth;
pub mod world;

#[cfg(test)]
mod tests;

pub use config::ServerConfig;
pub use runtime::RunningServer;
pub use sim::Sim;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
