//! The trace of a `writes` scenario: what crosses out of the ported code, in order (docs/client/UI-PORT.md § Oracle kinds).

use crate::graphic::Color;
use crate::tree::{CompId, NodeId, Ui, Vec2};

#[derive(Clone, Debug, PartialEq)]
pub enum Write {
    /// `GameObject.SetActive`, every call.
    Active(NodeId, bool),
    AnchorMin(NodeId, Vec2),
    AnchorMax(NodeId, Vec2),
    SizeDelta(NodeId, Vec2),
    /// A text's `color` / `margin` / `text` setter, every call.
    TextColor(CompId, Color),
    TextMargin(CompId, [f32; 4]),
    TextValue(CompId, String),
    /// A UnityEvent of a Rust.UI control, by field name.
    Event(CompId, &'static str, EventArg),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EventArg {
    None,
    Bool(bool),
    Float(f32),
}

impl Ui {
    pub(crate) fn write(&mut self, write: impl FnOnce() -> Write) {
        if let Some(writes) = &mut self.writes {
            writes.push(write());
        }
    }

    pub(crate) fn raise(&mut self, c: CompId, event: &'static str, arg: EventArg) {
        self.write(|| Write::Event(c, event, arg));
    }
}
