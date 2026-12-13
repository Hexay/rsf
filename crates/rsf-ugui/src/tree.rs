//! The hierarchy layout runs on: what GameObject, RectTransform and the component list hold for it.

use crate::canvas_group::CanvasGroup;
use crate::clipping::{Clipping, RectMask2D};
use crate::effects::MeshEffect;
use crate::fitters::{AspectRatioFitter, ContentSizeFitter, LayoutElement};
use crate::graphic::{ColorTween, Graphic};
use crate::group::LayoutGroup;
use crate::rust_layout::RustLayout;
use crate::scaler::Canvas;
use crate::stencil::Mask;
use crate::rust_layout_order::RustLayoutOrder;
use crate::rust_control::{Control, RustControl, RustStyler};
use crate::rust_style::StyleAsset;
use crate::rust_text::Text;
use crate::rust_toggle::ToggleAnimation;
use crate::ui_gradient::UiGradient;
use crate::writes::Write;
use crate::scroll_rect::{ScrollRect, ScrollTuning};
use crate::scrollbar::Scrollbar;
use crate::selectable::Selectable;
use crate::slider::Slider;
use crate::toggle::{Toggle, ToggleGroup};

pub type NodeId = usize;

/// Indexed by axis, like `Vector2`'s indexer.
pub type Vec2 = [f32; 2];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn size(&self) -> Vec2 {
        [self.width, self.height]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectTransform {
    pub anchor_min: Vec2,
    pub anchor_max: Vec2,
    pub pivot: Vec2,
    pub size_delta: Vec2,
    pub anchored_position: Vec2,
    pub local_scale: Vec2,
    pub(crate) rect: Rect,
    pub(crate) send_child_dimensions_change: bool,
}

impl Default for RectTransform {
    fn default() -> Self {
        Self {
            anchor_min: [0.5; 2],
            anchor_max: [0.5; 2],
            pivot: [0.5; 2],
            size_delta: [100.0; 2],
            anchored_position: [0.0; 2],
            local_scale: [1.0; 2],
            rect: Rect::default(),
            send_child_dimensions_change: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Kind {
    LayoutElement(LayoutElement),
    Group(LayoutGroup),
    ContentSizeFitter(ContentSizeFitter),
    AspectRatioFitter(AspectRatioFitter),
    /// Rust.UI's, here because the rebuild dispatches over this enum.
    RustLayout(RustLayout),
    RustLayoutOrder(RustLayoutOrder),
    Slider(Slider),
    Scrollbar(Scrollbar),
    Toggle(Toggle),
    ToggleGroup(ToggleGroup),
    ScrollRect(ScrollRect),
    Canvas(Canvas),
    CanvasGroup(CanvasGroup),
    /// An Image or a RawImage.
    Graphic(Graphic),
    /// Shadow, Outline or PositionAsUV1.
    MeshEffect(MeshEffect),
    /// The serialized padding and softness; the live state is `Ui::clip.masks`.
    RectMask2D(RectMask2D),
    Mask(Mask),
    /// Selectable itself or a Button.
    Selectable(Selectable),
    /// A TextMeshProUGUI as Rust.UI's RustText / RustIcon write to it.
    Text(Text),
    /// Coffee.UIEffects.UIGradient: the values RustButton stores on it.
    UiGradient(UiGradient),
    /// Rust.UI's RustControl family.
    RustControl(RustControl),
    RustStyler(RustStyler),
    EventSystem(crate::event_system::EventSystem),
    SelectProbe(crate::event_system::SelectProbe),
}

/// A coroutine parked on `yield return null`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Routine {
    /// LayoutGroup.DelayedSetDirty(rectTransform)
    DelayedSetDirty(NodeId),
    /// TweenRunner`1.Start on a Graphic's colour tween
    ColorTween(ColorTween),
    /// Button.OnFinishSubmit
    FinishSubmit { fade_time: f32, elapsed_time: f32 },
    /// RustToggle.AnimateTo
    ToggleAnimate(ToggleAnimation),
}

/// A control's `onValueChanged` invocation: the node it sits on and the argument.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ValueChanged {
    Float(NodeId, f32),
    Bool(NodeId, bool),
    Vec2(NodeId, Vec2),
    /// Button.onClick
    Click(NodeId),
    /// A SelectProbe's OnSelect (true) / OnDeselect, and the current selection it saw.
    Selected(NodeId, bool, Option<NodeId>),
}

/// `ICanvasElement` in the layout rebuild queue. A LayoutRebuilder is its layout root (rebuild.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CanvasElement {
    Rebuilder(NodeId),
    ScrollRect(CompId),
}

impl CanvasElement {
    /// `ICanvasElement.transform`
    pub(crate) fn transform(self) -> NodeId {
        match self {
            CanvasElement::Rebuilder(node) => node,
            CanvasElement::ScrollRect(c) => c.node,
        }
    }
}

impl Kind {
    /// `ILayoutElement`
    pub(crate) fn is_layout_element(&self) -> bool {
        matches!(self, Kind::LayoutElement(_) | Kind::Group(_) | Kind::ScrollRect(_) | Kind::RustControl(RustControl { control: Control::Button(_), .. }))
            || matches!(self, Kind::Graphic(g) if g.image().is_some())
    }

    /// `ILayoutController`
    pub(crate) fn is_layout_controller(&self) -> bool {
        matches!(self, Kind::Group(_) | Kind::ContentSizeFitter(_) | Kind::AspectRatioFitter(_) | Kind::RustLayout(_) | Kind::ScrollRect(_))
    }

    /// `ILayoutGroup`
    pub(crate) fn is_layout_group(&self) -> bool {
        matches!(self, Kind::Group(_) | Kind::RustLayout(_) | Kind::ScrollRect(_))
    }

    /// `ILayoutSelfController`
    pub(crate) fn is_self_controller(&self) -> bool {
        matches!(self, Kind::ContentSizeFitter(_) | Kind::AspectRatioFitter(_))
    }
}

#[derive(Clone, Debug)]
pub struct Component {
    pub enabled: bool,
    pub kind: Kind,
    pub(crate) awake: bool,
    pub(crate) on_enable_called: bool,
    pub(crate) started: bool,
}

impl Component {
    pub fn new(kind: Kind) -> Self {
        Self { enabled: true, kind, awake: false, on_enable_called: false, started: false }
    }
}

/// One component of one node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompId {
    pub node: NodeId,
    pub index: usize,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub active_self: bool,
    pub rt: RectTransform,
    pub components: Vec<Component>,
    /// `Object.name`, read by `Transform.Find`.
    pub name: String,
    pub(crate) live: bool,
}

#[derive(Default)]
pub struct Ui {
    pub nodes: Vec<Node>,
    /// RustText's measure; `None` = the stand-in's formula (rust_text.rs).
    pub text_measure: Option<Box<dyn crate::rust_text::TextMeasure>>,
    /// CanvasUpdateRegistry.m_LayoutRebuildQueue
    pub(crate) layout_rebuild_queue: Vec<CanvasElement>,
    pub(crate) performing_layout_update: bool,
    /// CanvasUpdateRegistry.m_GraphicRebuildQueue
    pub(crate) graphic_rebuild_queue: Vec<CompId>,
    pub(crate) performing_graphic_update: bool,
    /// RectMask2D clipping state by node (clip_tree.rs).
    pub clip: Clipping,
    /// `CanvasRenderer.hasMoved` is false for every renderer in the frame [`Ui::frame`] runs next.
    pub renderers_still: bool,
    pub(crate) pending_start: Vec<CompId>,
    /// Parked coroutines in the order started: (owner, id, state).
    pub(crate) coroutines: Vec<(CompId, u64, Routine)>,
    /// Ids StopCoroutine named since the running frame began to step.
    pub(crate) stopped_routines: Vec<u64>,
    pub(crate) routine_ids: u64,
    /// Exceptions PerformUpdate caught and logged.
    pub logged_exceptions: u32,
    /// Value-changed callbacks in the order raised; the caller drains it.
    pub events: Vec<ValueChanged>,
    /// `Time.unscaledDeltaTime` of the frame [`Ui::frame`] runs next.
    pub unscaled_delta_time: f32,
    pub scroll_tuning: ScrollTuning,
    /// Rust.UI StyleAssets, named by index.
    pub styles: Vec<StyleAsset>,
    /// `RustControl.IsDragging` (a static).
    pub rust_is_dragging: bool,
    /// When set, what the controls write, in order (writes.rs).
    pub writes: Option<Vec<Write>>,
    /// LeanTween and what it needs of the frame (lean_tween.rs).
    pub tweens: crate::lean_tween::Tweens,
    /// The EventSystem's and Selectable's statics.
    pub input: crate::event_system::InputState,
}

impl Ui {
    pub fn new() -> Self {
        Self::default()
    }

    /// A node as a loaded prefab holds it: nothing runs until [`Ui::activate`].
    pub fn add(&mut self, parent: Option<NodeId>, rt: RectTransform, components: Vec<Component>) -> NodeId {
        let id = self.nodes.len();
        for component in &components {
            self.clip_note_component(id, component);
        }
        self.nodes.push(Node { parent, children: Vec::new(), active_self: true, rt, components, name: String::new(), live: false });
        if let Some(p) = parent {
            self.nodes[p].children.push(id);
        }
        self.nodes[id].rt.rect = self.compute_rect(id);
        id
    }

    pub fn active_in_hierarchy(&self, id: NodeId) -> bool {
        let mut at = Some(id);
        while let Some(n) = at {
            if !self.nodes[n].active_self {
                return false;
            }
            at = self.nodes[n].parent;
        }
        true
    }

    pub(crate) fn comp(&self, c: CompId) -> &Component {
        &self.nodes[c.node].components[c.index]
    }

    pub(crate) fn comp_mut(&mut self, c: CompId) -> &mut Component {
        &mut self.nodes[c.node].components[c.index]
    }

    /// `Behaviour.isActiveAndEnabled` (= `UIBehaviour.IsActive()`).
    pub fn is_active_and_enabled(&self, c: CompId) -> bool {
        self.comp(c).enabled && self.active_in_hierarchy(c.node)
    }

    /// `GetComponents(typeof(I), list)`: the node's components of an interface, in order.
    pub(crate) fn components_where(&self, node: NodeId, of: fn(&Kind) -> bool) -> Vec<CompId> {
        let comps = &self.nodes[node].components;
        (0..comps.len()).filter(|&index| of(&comps[index].kind)).map(|index| CompId { node, index }).collect()
    }

    pub fn rect(&self, id: NodeId) -> Rect {
        self.nodes[id].rt.rect
    }
}
