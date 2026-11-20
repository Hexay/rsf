//! Vanilla's IO entity logic (electricity), engine-free: an [`graph::Io`] holds the entities by net
//! id, the static process queues, the IO entities' invokes, clocks and convars; the ported methods
//! mirror vanilla's (`/// port: Type.Method`), virtual calls dispatch by [`kind::Kind`] (`virt`).
//! The host (the server) owns entities, the network and saves; it calls in each frame
//! (`tick::frame`, `tick::late_update`) and turns `Io::sends` into messages. Checked against trace-oracle vectors: `task vectors`
//! (docs/net/PROBES.md § Vectors).

pub mod audio;
pub mod base;
pub mod battery;
pub mod biofuel;
pub mod biofuel_items;
pub mod pool;
pub mod powergrid;
pub mod biofuel_process;
pub mod catcher;
pub mod climate;
pub mod clock;
pub mod conn;
pub mod cover;
pub mod detector;
pub mod device;
pub mod dividers;
pub mod door_pair;
pub mod doors;
pub mod env;
pub mod fluid;
pub mod fluid_switch;
pub mod gates;
pub mod gearbox;
pub mod graph;
pub mod node;
pub mod nodes;
pub mod elevator;
pub mod crude;
pub mod oil;
pub mod treatment;
pub mod hopper;
pub mod igniter;
pub mod invoke;
pub mod kind;
pub mod kinetic;
pub mod laser;
pub mod lights;
pub mod liquid;
pub mod liquid_drain;
pub mod liquid_env;
pub mod liquid_push;
pub mod logic;
pub mod monument;
pub mod pad;
pub mod perlin;
pub mod prefab;
pub mod pump;
pub mod purifier;
pub mod rf;
pub mod rng;
pub mod solar;
pub mod spooky;
pub mod strobe;
pub mod sprinkler;
pub mod storage_monitor;
pub mod crafter;
pub mod adaptor;
pub mod conveyor;
pub mod industrial;
pub mod fog;
pub mod neon;
pub mod switches;
pub mod tesla;
pub mod tick;
pub mod trace;
pub mod turret;
pub mod vector;
pub mod virt;
pub mod wheel;
pub mod windmill;
pub mod workq;
