//! The emitted bodies ported code calls: one tagged `#[hit]` wrapper per vanilla method, the only
//! site a caller names. Its `/// port:` tag is what `tools/emit-gen.sh` emits; a hand port later
//! replaces the wrapper's body and drops its file (research/emit/DESIGN.md § Committed).

pub mod deep_sea;
pub mod getters;
pub mod hooks;
pub mod player;
pub mod rc;
