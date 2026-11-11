//! The rsf-vectors `Port` for this crate: each family's module claims the fns it ports.

mod doors;
mod oracle;
mod signs;

use std::collections::HashSet;

use rsf_vectors::Vector;
use rsf_vectors::check::{Observed, Port};

pub use oracle::UNRECORDED;

pub struct DeployPort;

impl Port for DeployPort {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        signs::run(v, probed).or_else(|| doors::run(v, probed))
    }
}
