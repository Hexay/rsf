//! Reader for the Rust client's Unity asset bundles: UnityFS container (memory-mapped),
//! SerializedFile + type trees, and typed views for meshes, textures, materials and prefabs.
//! Plan and audit: research/12-client-assets.md; crate notes: README.md.

pub mod anim;
pub mod assetbundle;
pub mod bc1;
pub mod behaviour;
pub mod builtin;
pub mod catalog;
pub mod crunch;
pub mod dxbc;
pub mod image;
pub mod install;
pub mod items;
pub mod layout;
pub mod localization;
pub mod lod;
pub mod loose;
pub mod manifest;
pub mod material;
pub mod mesh;
pub mod object;
pub mod prefab;
mod reader;
pub mod resolve;
pub mod scene;
pub mod section;
pub mod serialized;
pub mod shader;
pub mod sky;
pub mod stringpool;
pub mod terrain_meta;
pub mod texture;
pub mod tmpfont;
pub mod transform;
pub mod typed;
pub mod typetree;
pub mod unityfs;
pub mod upload;
pub mod vertex;

pub use object::{AssetRef, Value};
pub use resolve::{Library, Located, Resolver, SectionId};
pub use section::Section;
pub use serialized::SerializedFile;
pub use unityfs::Bundle;

#[cfg(test)]
mod tests;
