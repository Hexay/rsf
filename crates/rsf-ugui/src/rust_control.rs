//! Rust.UI's RustControl: the state flags, the style a state resolves to, and the dispatch to each control's
//! ApplyStyle. RustWrapper and RustStyler, small enough, live here too.

use crate::graphic::Color;
use crate::rust_button::RustButton;
use crate::rust_slider::RustSlider;
use crate::rust_style::{StyleAsset, StyleColorSet, StyleGroup};
use crate::rust_toggle::RustToggle;
use crate::tree::{CompId, Kind, NodeId, Ui};

/// `RustControl.State` flags.
pub const HOVERED: i32 = 2;
pub const PRESSED: i32 = 4;
pub const DISABLED: i32 = 0x10;

#[derive(Clone, Debug)]
pub enum Control {
    /// RustWrapper and its `Text`.
    Wrapper(Option<CompId>),
    Button(RustButton),
    Toggle(RustToggle),
    Slider(RustSlider),
}

#[derive(Clone, Debug)]
pub struct RustControl {
    /// `_styles`: an index into `Ui::styles`.
    pub styles: Option<usize>,
    pub use_custom_style: bool,
    /// `_embeddedNormal` … `_embeddedDisabled`
    pub embedded: StyleAsset,
    pub current_state: i32,
    pub control: Control,
}

impl RustControl {
    pub fn new(control: Control) -> Self {
        Self { styles: None, use_custom_style: false, embedded: StyleAsset::default(), current_state: 0, control }
    }

    /// port: RustControl.get_IsDisabled
    pub fn is_disabled(&self) -> bool {
        self.current_state & DISABLED != 0
    }

    /// port: RustControl.get_IsPressed
    pub fn is_pressed(&self) -> bool {
        self.current_state & PRESSED != 0
    }

    /// port: RustControl.get_IsHovered
    pub fn is_hovered(&self) -> bool {
        self.current_state & HOVERED != 0
    }
}

/// `RustStyler`
#[derive(Clone, Debug, Default)]
pub struct RustStyler {
    pub styles: Option<usize>,
    /// `StyleGroup` as its integer.
    pub group: i32,
    pub foreground: Vec<Option<CompId>>,
    pub background: Vec<Option<CompId>>,
    pub icon: Vec<Option<CompId>>,
}

impl Ui {
    pub fn rust_control(&self, c: CompId) -> &RustControl {
        match &self.comp(c).kind {
            Kind::RustControl(control) => control,
            _ => panic!("not a RustControl"),
        }
    }

    pub fn rust_control_mut(&mut self, c: CompId) -> &mut RustControl {
        match &mut self.comp_mut(c).kind {
            Kind::RustControl(control) => control,
            _ => panic!("not a RustControl"),
        }
    }

    /// `GetComponent<Image>()`
    pub(crate) fn image_on(&self, node: NodeId) -> Option<CompId> {
        self.components_where(node, |k| matches!(k, Kind::Graphic(_))).first().copied()
    }

    /// port: RustControl.get_Styles
    /// port: RustToggle.get_Styles
    pub(crate) fn rust_control_styles(&self, c: CompId) -> Option<StyleAsset> {
        let control = self.rust_control(c);
        if let Control::Toggle(toggle) = &control.control
            && !toggle.value
        {
            return toggle.style_off.map(|style| self.styles[style]);
        }
        if !control.use_custom_style {
            return control.styles.map(|style| self.styles[style]);
        }
        Some(control.embedded)
    }

    /// port: RustControl.get_CurrentStyleCollection — None where the original dereferences a null style.
    pub(crate) fn rust_control_current_style_collection(&self, c: CompId) -> Option<StyleColorSet> {
        let styles = self.rust_control_styles(c)?;
        let control = self.rust_control(c);
        let mut result = StyleColorSet::new(&styles.normal);
        if control.is_hovered() && !self.rust_is_dragging {
            result.apply(&styles.hovered);
        }
        if control.is_pressed() {
            result.apply(&styles.pressed);
        }
        if control.is_disabled() {
            result.apply(&styles.disabled);
        }
        Some(result)
    }

    /// port: RustControl.set_Styles
    pub fn rust_control_set_styles(&mut self, c: CompId, value: Option<usize>) {
        self.rust_control_mut(c).styles = value;
        self.rust_control_apply_styles(c);
    }

    /// port: RustControl.OnEnable
    /// port: RustControl.ApplyStyles
    pub fn rust_control_apply_styles(&mut self, c: CompId) {
        if let Control::Toggle(_) = self.rust_control(c).control {
            return self.rust_toggle_apply_styles(c);
        }
        let Some(style) = self.rust_control_current_style_collection(c) else { return };
        match self.rust_control(c).control {
            Control::Wrapper(text) => self.rust_wrapper_apply_style(c, text, &style),
            Control::Button(_) => self.rust_button_apply_style(c, &style),
            Control::Slider(_) => self.rust_slider_apply_style(c, &style),
            Control::Toggle(_) => {}
        }
    }

    /// port: RustWrapper.ApplyStyle
    fn rust_wrapper_apply_style(&mut self, c: CompId, text: Option<CompId>, style: &StyleColorSet) {
        if let Some(text) = text {
            self.text_set_color(text, style.fg);
        }
        if let Some(component) = self.image_on(c.node) {
            self.graphic_set_color(component, style.bg);
        }
    }

    /// port: RustControl.OnPointerEnter
    /// port: RustControl.OnPointerExit
    pub fn rust_control_on_pointer_inside(&mut self, c: CompId, inside: bool) {
        if let Control::Button(_) = self.rust_control(c).control {
            return self.rust_button_on_pointer_inside(c, inside);
        }
        self.rust_control_set_flag(c, HOVERED, inside);
        self.rust_control_apply_styles(c);
    }

    pub(crate) fn rust_control_set_flag(&mut self, c: CompId, flag: i32, value: bool) {
        let state = &mut self.rust_control_mut(c).current_state;
        if value { *state |= flag } else { *state &= !flag }
    }

    /// port: RustControl.SetDisabled
    pub fn rust_control_set_disabled(&mut self, c: CompId, value: bool) {
        if self.rust_control(c).is_disabled() != value {
            self.rust_control_set_flag(c, DISABLED, value);
            self.rust_control_apply_styles(c);
        }
    }

    /// port: RustControl.SetPressed
    pub fn rust_control_set_pressed(&mut self, c: CompId, value: bool) {
        if self.rust_control(c).is_pressed() != value {
            self.rust_control_set_flag(c, PRESSED, value);
            self.rust_control_apply_styles(c);
        }
    }

    pub fn rust_styler_mut(&mut self, c: CompId) -> &mut RustStyler {
        match &mut self.comp_mut(c).kind {
            Kind::RustStyler(styler) => styler,
            _ => panic!("not a RustStyler"),
        }
    }

    /// port: RustStyler.set_Styles
    pub fn rust_styler_set_styles(&mut self, c: CompId, value: Option<usize>) {
        self.rust_styler_mut(c).styles = value;
        self.rust_styler_apply_styles(c);
    }

    /// port: RustStyler.set_Group
    pub fn rust_styler_set_group(&mut self, c: CompId, value: i32) {
        self.rust_styler_mut(c).group = value;
        self.rust_styler_apply_styles(c);
    }

    /// port: RustStyler.GetStyleGroup
    fn rust_styler_style_group(&mut self, c: CompId) -> Option<StyleGroup> {
        let index = self.rust_styler_mut(c).styles?;
        let styles = self.styles[index];
        Some(match self.rust_styler_mut(c).group {
            1 => styles.hovered.group,
            2 => styles.pressed.group,
            3 => styles.disabled.group,
            _ => styles.normal,
        })
    }

    /// port: RustStyler.ApplyStyles
    fn rust_styler_apply_styles(&mut self, c: CompId) {
        let Some(style_group) = self.rust_styler_style_group(c) else { return };
        let styler = self.rust_styler_mut(c).clone();
        let lists: [(Vec<Option<CompId>>, Color); 3] = [(styler.foreground, style_group.fg), (styler.background, style_group.bg), (styler.icon, style_group.icon)];
        for (graphics, color) in lists {
            for graphic in graphics.into_iter().flatten() {
                self.graphic_set_color(graphic, color);
            }
        }
    }
}
