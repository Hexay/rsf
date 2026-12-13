//! ExecuteEvents and the event data it carries: which components of an object hear a handler, in order.

use crate::rust_control::Control;
use crate::tree::{CompId, Kind, NodeId, Ui, Vec2};

/// `MoveDirection`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveDirection {
    Left,
    Up,
    Right,
    Down,
    None,
}

/// `PointerEventData.InputButton`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputButton {
    #[default]
    Left,
    Right,
    Middle,
}

/// `AxisEventData`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisEventData {
    pub move_vector: Vec2,
    pub move_dir: MoveDirection,
}

/// `PointerEventData` as the ported handlers read it. No raycaster module: both event cameras are null.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEventData {
    pub button: InputButton,
    pub position: Vec2,
    pub delta: Vec2,
    pub scroll_delta: Vec2,
    pub display_index: i32,
    /// `pointerPressRaycast.screenPosition`
    pub press_screen_position: Vec2,
    /// `pointerPressRaycast.displayIndex`
    pub press_display_index: i32,
    pub use_drag_threshold: bool,
}

impl Default for PointerEventData {
    fn default() -> Self {
        Self { button: InputButton::Left, position: [0.0; 2], delta: [0.0; 2], scroll_delta: [0.0; 2], display_index: 0, press_screen_position: [0.0; 2], press_display_index: 0, use_drag_threshold: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EventPayload {
    Base,
    Axis(AxisEventData),
    Pointer(PointerEventData),
}

/// `BaseEventData` and its subclasses: the EventSystem it was made on and the payload.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EventData {
    pub event_system: Option<CompId>,
    pub payload: EventPayload,
}

impl EventData {
    pub fn base(event_system: Option<CompId>) -> Self {
        Self { event_system, payload: EventPayload::Base }
    }

    pub fn axis(event_system: Option<CompId>, move_dir: MoveDirection, move_vector: Vec2) -> Self {
        Self { event_system, payload: EventPayload::Axis(AxisEventData { move_vector, move_dir }) }
    }

    pub fn pointer(event_system: Option<CompId>, pointer: PointerEventData) -> Self {
        Self { event_system, payload: EventPayload::Pointer(pointer) }
    }
}

/// One `ExecuteEvents.EventFunction`, named after its handler interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handler {
    PointerEnter,
    PointerExit,
    PointerDown,
    PointerUp,
    PointerClick,
    InitializePotentialDrag,
    BeginDrag,
    Drag,
    EndDrag,
    Scroll,
    Select,
    Deselect,
    Move,
    Submit,
    Cancel,
}

impl Handler {
    /// The handlers whose `Execute` validates the data as PointerEventData.
    fn takes_pointer(self) -> bool {
        use Handler::*;
        matches!(self, PointerEnter | PointerExit | PointerDown | PointerUp | PointerClick | InitializePotentialDrag | BeginDrag | Drag | EndDrag | Scroll)
    }
}

impl Kind {
    /// Whether the component's class implements the handler's interface.
    fn implements(&self, handler: Handler) -> bool {
        use Handler::*;
        let selectable = matches!(handler, Move | PointerDown | PointerUp | PointerEnter | PointerExit | Select | Deselect);
        match self {
            Kind::Selectable(s) => selectable || (s.button && matches!(handler, PointerClick | Submit)),
            Kind::Toggle(_) => selectable || matches!(handler, PointerClick | Submit),
            Kind::Slider(_) => selectable || matches!(handler, Drag | InitializePotentialDrag),
            Kind::Scrollbar(_) => selectable || matches!(handler, BeginDrag | Drag | InitializePotentialDrag),
            Kind::ScrollRect(_) => matches!(handler, InitializePotentialDrag | BeginDrag | EndDrag | Drag | Scroll),
            Kind::SelectProbe(_) => matches!(handler, Select | Deselect),
            Kind::RustControl(control) => {
                matches!(handler, PointerEnter | PointerExit)
                    || match control.control {
                        Control::Button(_) => matches!(handler, PointerDown | PointerUp | PointerClick),
                        Control::Toggle(_) => handler == PointerDown,
                        Control::Slider(_) => matches!(handler, PointerDown | PointerUp | Drag | InitializePotentialDrag),
                        _ => false,
                    }
            }
            _ => false,
        }
    }
}

impl Ui {
    /// port: ExecuteEvents.GetEventList
    /// port: ExecuteEvents.ShouldSendToComponent
    fn event_list(&self, go: Option<NodeId>, handler: Handler) -> Vec<CompId> {
        let Some(go) = go.filter(|&go| self.active_in_hierarchy(go)) else { return Vec::new() };
        self.nodes[go].components.iter().enumerate().filter(|(_, c)| c.kind.implements(handler) && c.enabled).map(|(index, _)| CompId { node: go, index }).collect()
    }

    /// port: ExecuteEvents.Execute
    pub fn execute(&mut self, target: Option<NodeId>, event_data: &mut EventData, handler: Handler) -> bool {
        let list = self.event_list(target, handler);
        for &c in &list {
            // port: ExecuteEvents.ValidateEventData — the throw is caught and logged by Execute.
            let valid = match event_data.payload {
                EventPayload::Pointer(_) => true,
                EventPayload::Axis(_) => !handler.takes_pointer(),
                EventPayload::Base => !handler.takes_pointer() && handler != Handler::Move,
            };
            if valid {
                self.dispatch_event(c, event_data, handler);
            } else {
                self.logged_exceptions += 1;
            }
        }
        !list.is_empty()
    }

    /// port: ExecuteEvents.GetEventChain
    /// port: ExecuteEvents.ExecuteHierarchy
    pub fn execute_hierarchy(&mut self, root: Option<NodeId>, event_data: &mut EventData, handler: Handler) -> Option<NodeId> {
        let mut event_chain = Vec::new();
        let mut transform = root;
        while let Some(node) = transform {
            event_chain.push(node);
            transform = self.nodes[node].parent;
        }
        event_chain.into_iter().find(|&node| self.execute(Some(node), event_data, handler))
    }

    /// port: ExecuteEvents.CanHandleEvent
    pub fn can_handle_event(&self, go: Option<NodeId>, handler: Handler) -> bool {
        !self.event_list(go, handler).is_empty()
    }

    /// port: ExecuteEvents.GetEventHandler
    pub fn get_event_handler(&self, root: Option<NodeId>, handler: Handler) -> Option<NodeId> {
        let mut transform = root;
        while let Some(node) = transform {
            if self.can_handle_event(Some(node), handler) {
                return Some(node);
            }
            transform = self.nodes[node].parent;
        }
        None
    }

    /// The handler's interface method on one component.
    /// port: Slider.OnInitializePotentialDrag
    /// port: Scrollbar.OnInitializePotentialDrag
    fn dispatch_event(&mut self, c: CompId, event_data: &mut EventData, handler: Handler) {
        use Handler::*;
        if handler == Move {
            return self.dispatch_move(c, event_data);
        }
        let mut no_pointer = PointerEventData::default();
        let pointer = match &mut event_data.payload {
            EventPayload::Pointer(pointer) => pointer,
            _ => &mut no_pointer,
        };
        let left = pointer.button == InputButton::Left;
        match (&self.comp(c).kind, handler) {
            (Kind::SelectProbe(_), Select | Deselect) => self.select_probe_handle(c, handler == Select),
            (Kind::RustControl(_), _) => self.rust_control_dispatch(c, pointer, handler),
            (Kind::ScrollRect(_), InitializePotentialDrag) => self.scroll_on_initialize_potential_drag(c, pointer),
            (Kind::ScrollRect(_), BeginDrag) => self.scroll_on_begin_drag(c, pointer),
            (Kind::ScrollRect(_), Drag) => self.scroll_on_drag(c, pointer),
            (Kind::ScrollRect(_), EndDrag) => self.scroll_on_end_drag(c, pointer),
            (Kind::ScrollRect(_), Scroll) => self.scroll_on_scroll(c, pointer.scroll_delta),
            (Kind::Slider(_) | Kind::Scrollbar(_), InitializePotentialDrag) => pointer.use_drag_threshold = false,
            (Kind::Slider(_), PointerDown) => self.slider_on_pointer_down(c, pointer),
            (Kind::Slider(_), Drag) => self.slider_on_drag(c, pointer),
            (Kind::Scrollbar(_), PointerDown) => self.scrollbar_on_pointer_down(c, pointer),
            (Kind::Scrollbar(_), PointerUp) => self.scrollbar_on_pointer_up(c, pointer),
            (Kind::Scrollbar(_), BeginDrag) => self.scrollbar_on_begin_drag(c, pointer),
            (Kind::Scrollbar(_), Drag) => self.scrollbar_on_drag(c, pointer),
            (_, PointerDown) => self.selectable_on_pointer_down(c, left),
            (_, PointerUp) => self.selectable_on_pointer_up(c, left),
            (_, PointerEnter) => self.selectable_on_pointer_inside(c, true),
            (_, PointerExit) => self.selectable_on_pointer_inside(c, false),
            (_, Select) => self.selectable_on_selection(c, true),
            (_, Deselect) => self.selectable_on_selection(c, false),
            (Kind::Toggle(_), PointerClick) => self.toggle_on_pointer_click(c, left),
            (Kind::Toggle(_), Submit) => self.toggle_on_submit(c),
            (Kind::Selectable(_), PointerClick) => self.button_on_pointer_click(c, left),
            (Kind::Selectable(_), Submit) => self.button_on_submit(c),
            _ => {}
        }
    }
}
