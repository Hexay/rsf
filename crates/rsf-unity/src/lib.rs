//! Unity and Mono built-ins as build 26139947's Linux server evaluates them, bit-exact (oracle
//! `unity_math_cal.json`, tests/). Engine-free crates call these instead of hand-writing Unity math;
//! rsf-server re-exports them as `math::{mathf, unity, rot, dotnet_sort}`.
//!
//! `/// port:` fns here carry no `#[hit]` (rsf-server's probe attribute): a change in this crate
//! selects ALL regress entries (docs/net/replay/REGRESS.md § Selective gate).

pub mod arr;
pub mod dotnet_guid;
pub mod dotnet_random;
pub mod dotnet_sort;
pub mod mathf;
pub mod perlin;
pub mod rot;
pub mod unity;
pub mod wide;
