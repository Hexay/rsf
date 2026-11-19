//! rsf-server's in-process tests, outside the lib so an edit rebuilds the lib once (docs/server/SERVER.md § Tests).
#![allow(clippy::unwrap_used, clippy::expect_used)]

// `crate::<lib module>` paths in `tests/` resolve to the lib through this glob, as they did in-tree.
use rsf_server::*;

mod tests;
mod unit;
