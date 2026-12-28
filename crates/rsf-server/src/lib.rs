//! A from-scratch server for Facepunch's Rust. One synchronous sim thread owns the bevy_ecs
//! `World` and runs named fixed-rate schedules; tokio runs the RakNet driver; channels connect
//! them. Design, port ledger convention and results: docs/server/SERVER.md.
//!
//! Layers: `net` (transport bridge) → `conn` (connection lifecycle, ports of `ServerMgr`,
//! `ConnectionAuth`) → `entity` (networkables, visibility, players) → `world` (the loaded map).
//! `sim` assembles the World and schedules; `runtime` wires threads and channels.

pub mod admin;
pub mod animal;
pub mod autoturret;
pub mod base;
pub mod blueprints;
pub mod building;
pub mod children;
pub mod clans;
pub mod clocks;
pub mod combat;
pub mod config;
pub mod conn;
pub mod console;
pub mod console_args;
pub mod craft;
pub mod deep_sea;
pub mod deep_sea_close;
pub mod deep_sea_misc_port;
pub mod deep_sea_sync;
pub mod deep_sea_dump;
pub mod deep_sea_life;
pub mod deep_sea_nav;
pub mod deep_sea_open;
pub mod deep_sea_portals;
pub mod deep_sea_load;
pub mod deep_sea_markers;
pub mod deep_sea_rad;
pub mod deep_sea_wipe;
pub mod deep_sea_scatter;
pub mod deep_sea_spawners;
pub mod deep_sea_terrain;
pub mod deep_sea_travel;
pub mod deployable;
pub mod determinism;
pub mod dive_buoy;
pub mod director;
pub mod emit;
pub mod entity;
pub mod events;
pub mod farming;
pub mod gather;
pub mod io;
pub mod guns;
pub mod item;
pub mod item_act;
pub mod item_create;
pub mod item_menu;
pub mod item_mod;
pub mod liquid;
pub mod livestock;
pub mod item_physics;
pub mod lifecycle;
pub mod loot;
pub mod math;
pub mod melee;
pub mod metabolism;
pub mod metal_detector_source;
pub mod monument_blocker;
pub mod monument_blocker_port;
pub mod missions;
pub mod modifiers;
pub mod net;
pub mod notify;
pub mod npc;
pub mod occlusion;
pub mod parent;
pub mod persist;
pub mod physics;
pub mod plugins;
pub mod populate;
pub mod privilege;
pub mod probe;
pub mod radiation_sphere;
pub mod radiation_zone_port;
pub mod rand;
pub mod rcon;
pub mod rpc_router;
pub mod rpc_surface;
pub mod runtime;
pub mod scenario;
pub mod schedule;
pub mod sim;
pub mod spawn;
pub mod spawn_group;
pub mod stability;
pub mod teams;
pub mod testing;
pub mod truth;
pub mod users;
pub mod vector;
pub mod vehicle;
pub mod watch;
pub mod weapons;
pub mod world;

pub use config::ServerConfig;
pub use runtime::RunningServer;
pub use sim::Sim;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
