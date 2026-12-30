//! Small deployable families of vanilla's server, engine-free (docs/server/DEPLOYABLES.md): one
//! module per family, the server's `deployable/` drives them. [`vector`] checks every port against
//! the trace-oracle vectors under data/vectors (docs/net/PROBES.md § Vectors).

pub mod cctv;
pub mod conditional_model;
pub mod doors;
pub mod env;
pub mod file_storage;
pub mod lz4net;
pub mod mailbox;
pub mod ovens;
pub mod quarry;
pub mod racks;
pub mod rng;
pub mod sculpt;
pub mod sculpt_mesh;
pub mod sculpt_shapes;
pub mod signs;
pub mod syncvars;
pub mod traps;
pub mod turrets;
pub mod vector;
pub mod vending;

/// `BaseEntity.Flags` the families read.
pub mod flags {
    pub const ON: i32 = 0x2;
    pub const LOCKED: i32 = 0x10;
    pub const RESERVED3: i32 = 0x200;
}
