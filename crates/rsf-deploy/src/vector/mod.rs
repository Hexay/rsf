//! The rsf-vectors `Port` for this crate: each family's module claims the fns it ports.

mod bag;
mod cctv;
mod doors;
mod doors_push;
mod item_info;
mod mailbox;
mod mannequin;
mod oracle;
mod ovens;
mod ovens_env;
mod quarry;
mod racks;
mod racks_env;
mod shopfront;
mod signs;
mod toggle;
mod traps;
mod turrets;
mod turrets_env;
mod vending;
mod vending_env;
mod vending_node;

use std::collections::HashSet;

use rsf_vectors::Vector;
use rsf_vectors::check::{Observed, Port};

pub use oracle::UNRECORDED;

pub struct DeployPort;

impl Port for DeployPort {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        signs::run(v, probed).or_else(|| doors::run(v, probed)).or_else(|| vending::run(v, probed)).or_else(|| shopfront::run(v, probed))
            .or_else(|| racks::run(v, probed))
            .or_else(|| mannequin::run(v, probed))
            .or_else(|| ovens::run(v, probed))
            .or_else(|| traps::run(v, probed))
            .or_else(|| mailbox::run(v, probed))
            .or_else(|| quarry::run(v, probed))
            .or_else(|| cctv::run(v, probed))
            .or_else(|| toggle::run(v, probed))
            .or_else(|| turrets::run(v, probed))
    }

    fn ignored(&self, _ty: &str, field: &str) -> bool {
        ovens::UNMODELLED.contains(&field) || field == traps::HURT_TARGET || turrets::ignored(field)
    }
}
