//! Facepunch.Flexbox's layout computation (the engine under Rust's UI), ported statement by
//! statement and checked bit for bit against the install's own DLL: `tools/uioracle` runs the
//! original code over seeded scenarios, `tests/vectors.rs` replays them here
//! (docs/client/UI-PORT.md). Float math is plain f32: the client is IL2CPP, which does not widen
//! like the server's Mono (rsf-unity's `wide`).

mod base;
mod columns;
mod cross;
mod element;
mod leaf;
mod style;
mod transition;
mod transition_host;
mod tree;

pub use columns::{ColumnParameters, FlexColumnsElement};
pub use element::FlexElement;
pub use leaf::{FlexAspectRatio, FlexText};
pub use style::{FlexAlign, FlexAlignSelf, FlexDirection, FlexJustify, FlexLength, FlexPadding, FlexUnit, FlexValue, ItemStyle};
pub use transition::{Definition, FlexTransition, TransitionCallback, Transitions, transition_property};
pub use tree::{Axis,ElementBase, FlexNode, Kind, Node, NodeId, RectTransform, TextMeasure, Tree, Vec2};
