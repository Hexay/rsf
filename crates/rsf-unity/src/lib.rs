//! Unity and Mono built-ins as build 26139947's Linux server evaluates them, bit-exact (oracle
//! `unity_math_cal.json`, tests/). Engine-free crates call these instead of hand-writing Unity math;
//! rsf-server re-exports them as `math::{mathf, unity, rot, dotnet_sort}`.
//!
//! `/// port:` fns here carry `#[cover]` (rsf-port): a change inside one selects the regress entries
//! that reached it; any other change selects ALL (docs/net/replay/REGRESS.md § Selective gate).

#[macro_use]
extern crate rsf_port;

pub mod arr;
pub use rsf_cast as cast;
pub mod distance_field;
pub mod dotnet_guid;
pub mod dotnet_random;
pub mod dotnet_sort;
pub mod mathf;
pub mod perlin;
pub mod random;
pub mod rot;
pub mod seed;
pub mod time;
pub mod umath;
pub mod unity;
pub mod wide;
