//! Rendering fidelity harness: vanilla Rust client vs rsf-game, scene by scene. See
//! docs/client/FIDELITY.md. Without features only the shared model builds (scene files, presets,
//! the signal file, clock and angle conversions): rsf-server's director and rsf-game use that.

pub mod angles;
pub mod client_clock;
pub mod clientcfg;
pub mod clock;
pub mod drawlist;
pub mod exr;
pub mod gbuffer;
pub mod meta;
pub mod oursinfo;
pub mod preset;
pub mod scenes;
pub mod signal;
pub mod state;

#[cfg(feature = "compare")]
pub mod align;
#[cfg(feature = "compare")]
mod align_tiles;
#[cfg(feature = "compare")]
pub mod allow;
#[cfg(feature = "compare")]
pub mod attrib;
#[cfg(feature = "compare")]
pub mod color;
#[cfg(feature = "compare")]
pub mod edges;
#[cfg(feature = "compare")]
pub mod heatmap;
#[cfg(feature = "compare")]
pub mod img;
#[cfg(feature = "compare")]
pub mod metrics;
#[cfg(feature = "compare")]
pub mod pair;
#[cfg(feature = "compare")]
pub mod passes;
#[cfg(feature = "compare")]
pub mod report;
#[cfg(feature = "compare")]
pub mod run;
#[cfg(feature = "compare")]
pub mod ssim;
#[cfg(feature = "compare")]
pub mod statediff;

#[cfg(all(windows, feature = "capture"))]
pub mod capture;
