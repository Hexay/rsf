//! UnityEngine.UI's layout system (LayoutRebuilder, the layout groups, the fitters, LayoutElement,
//! LayoutUtility, CanvasScaler) and Rust.UI's RustLayout, which plugs into it, ported statement by statement and checked bit for bit against the
//! install's own DLL: `tools/uioracle` runs the original over seeded scenarios, `tests/vectors.rs`
//! replays them here (docs/client/UI-PORT.md). Float math is plain f32, as IL2CPP evaluates it.
//!
//! `native` is the exception: Unity's RectTransform and player loop are native code no DLL holds, so
//! that module is a model shared with the oracle's stand-in, not a judged port (UI-PORT.md § Native model).

// `!(a < b)` is the C# as written and differs from `a >= b` on NaN.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod button;
mod canvas_group;
mod clip_perform;
mod clip_rects;
mod clip_tree;
mod clipping;
mod color_block;
mod drag_controls;
mod effects;
mod graphic_transform;
mod event_system;
mod rust_events;
mod screen;
mod scroll_drag;
mod execute_events;
mod fitters;
mod navigation;
mod image;
mod image_fill;
mod image_tiled;
mod sprite;
mod stencil;
mod vertex_helper;
mod graphic;
mod graphic_rebuild;
mod graphic_set;
mod grid;
mod group;
mod hv;
mod lean_tween;
mod native;
mod rebuild;
mod rect_transform;
mod hierarchy;
mod messages;
mod rust_button;
mod rust_button_tween;
mod rust_control;
mod rust_layout;
mod rust_layout_order;
mod rust_slider;
mod rust_style;
mod rust_text;
mod rust_toggle;
mod selectable;
mod ui_gradient;
mod writes;
mod scroll_layout;
pub mod scroll_math;
mod scroll_rect;
mod scroll_update;
mod space;
mod scrollbar;
mod slider;
mod toggle;
mod scaler;
mod tree;
mod utility;

pub use canvas_group::CanvasGroup;
pub use clip_rects::{canvas_rect, graphic_root_canvas_rect, mask_root_canvas_rect};
pub use clipping::{ClipCanvas, ClipGroup, Clippable, Clipping, RectMask2D};
pub use color_block::ColorBlock;
pub use drag_controls::ScrollbarDrag;
pub use scroll_drag::ScrollDrag;
pub use event_system::{EventSystem, InputState, Reentry, SelectProbe};
pub use execute_events::{AxisEventData, EventData, EventPayload, Handler, InputButton, MoveDirection, PointerEventData};
pub use navigation::{Navigation, NavigationMode};
pub use effects::{MeshEffect, MeshSource, RawImage, Shadow, do_mesh_generation};
pub use graphic_transform::{GraphicTransform, Matrix as TransformMatrix};
pub use image::{FillMethod, GraphicGeometry, Image, ImageType, graphic_populate_mesh};
pub use sprite::{Sprite, Texture};
pub use vertex_helper::{Color32, UiVertex, Vec4, VertexHelper, color32};
pub use graphic::{Color, Graphic, GraphicSource, Rendered};
pub use graphic_set::{ImageProperty, ShadowProperty};
pub use stencil::{Mask, Masking, Material, StencilMaterial};
pub use selectable::{Selectable, SelectionState, Transition};
pub use fitters::{AspectMode, AspectRatioFitter, ContentSizeFitter, FitMode, LayoutElement};
pub use grid::{Constraint, GridLayoutGroup};
pub use group::{GroupKind, LayoutGroup, RectOffset};
pub use hv::HorizontalOrVerticalLayoutGroup;
pub use lean_tween::{TweenCallback, TweenHook, Tweens};
pub use rebuild::LayoutException;
pub use rect_transform::Edge;
pub use rust_layout::{LayoutMode, RustLayout};
pub use rust_layout_order::RustLayoutOrder;
pub use rust_button::RustButton;
pub use rust_button_tween::GradientTween;
pub use rust_control::{Control, RustControl, RustStyler};
pub use rust_slider::RustSlider;
pub use rust_style::{OverrideGroup, StyleAsset, StyleColorSet, StyleGroup, TweenGroup};
pub use rust_text::{Text, TextMeasure};
pub use rust_toggle::RustToggle;
pub use ui_gradient::UiGradient;
pub use writes::{EventArg, Write};
pub use scaler::{Canvas, CanvasScaler, ScaleMode, ScreenMatchMode, Unit};
pub use scroll_rect::{ScrollRect, ScrollTuning, ScrollbarVisibility};
pub use scrollbar::Scrollbar;
pub use slider::{Direction, Slider};
pub use toggle::{Toggle, ToggleGroup};
pub use tree::{CompId, Component, Kind, Node, NodeId, Rect, RectTransform, Ui, ValueChanged, Vec2};
pub use utility::Property;
