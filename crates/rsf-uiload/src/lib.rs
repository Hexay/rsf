//! UI prefabs of the player's install, loaded into the engine-free UI trees: the GameObject / RectTransform
//! hierarchy and each ported component with its serialized fields into `rsf_ugui::Ui` and
//! `rsf_flexbox::Tree`; everything else kept by name and counted (`census`). `scenario` writes a loaded
//! prefab as a uioracle scenario and `replay` runs it here, so the install's own DLLs judge the loader and
//! the ports on real hierarchies (docs/client/UI-PORT.md § Oracle kinds, `Prefab.Layout`).

pub mod assets;
pub mod census;
pub mod compare;
pub mod draw;
mod fields;
pub mod install;
pub mod instantiate;
mod kinds;
pub mod kinds_flex;
mod kinds_graphic;
pub mod kinds_rust;
pub mod model;
pub mod ported;
pub mod read;
pub mod replay;
pub mod sample;
pub mod scenario;
pub mod text;
mod settle;
mod value;

#[cfg(test)]
mod tests;

pub use instantiate::{Instance, instantiate, instantiate_flex};
pub use model::{PComp, PNode, Port, Prefab};
pub use read::Loader;
