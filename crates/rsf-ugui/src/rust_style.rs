//! Rust.UI's StyleAsset and the colour set a RustControl resolves from it.

use crate::graphic::Color;

const BLACK: Color = [0.0, 0.0, 0.0, 1.0];
const WHITE: Color = [1.0; 4];

/// `StyleAsset.Group`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StyleGroup {
    pub use_gradient: bool,
    /// `UIGradient.Direction` as its integer.
    pub gradient_direction: i32,
    pub bg_start: Color,
    pub bg_end: Color,
    pub bg_offset: f32,
    pub bg: Color,
    pub fg: Color,
    pub icon: Color,
}

impl Default for StyleGroup {
    fn default() -> Self {
        Self { use_gradient: false, gradient_direction: 1, bg_start: BLACK, bg_end: BLACK, bg_offset: 0.5, bg: BLACK, fg: WHITE, icon: WHITE }
    }
}

/// `StyleAsset.OverrideGroup`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverrideGroup {
    pub group: StyleGroup,
    pub override_bg: bool,
    pub override_fg: bool,
    pub override_icon: bool,
}

impl Default for OverrideGroup {
    fn default() -> Self {
        Self { group: StyleGroup::default(), override_bg: true, override_fg: true, override_icon: true }
    }
}

/// `StyleAsset.TweenGroup`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TweenGroup {
    pub duration: f32,
    /// A `LeanTweenType`.
    pub ease: i32,
    /// `Curve`: an index into [`crate::Tweens::curves`].
    pub curve: Option<usize>,
}

/// `StyleAsset`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StyleAsset {
    /// `ShouldTween`: the application is always playing here.
    pub tween: bool,
    pub transition: TweenGroup,
    pub normal: StyleGroup,
    pub hovered: OverrideGroup,
    pub pressed: OverrideGroup,
    pub disabled: OverrideGroup,
}

/// `StyleColorSet`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StyleColorSet {
    pub use_gradient: bool,
    pub gradient_direction: i32,
    pub bg_start: Color,
    pub bg_end: Color,
    pub bg_offset: f32,
    pub bg: Color,
    pub fg: Color,
    pub icon: Color,
}

impl StyleColorSet {
    /// port: StyleColorSet..ctor
    pub fn new(base_colors: &StyleGroup) -> Self {
        Self {
            use_gradient: base_colors.use_gradient,
            gradient_direction: base_colors.gradient_direction,
            bg_start: base_colors.bg_start,
            bg_end: base_colors.bg_end,
            bg_offset: base_colors.bg_offset,
            bg: base_colors.bg,
            fg: base_colors.fg,
            icon: base_colors.icon,
        }
    }

    /// port: StyleColorSet.Apply
    pub fn apply(&mut self, override_colors: &OverrideGroup) {
        if override_colors.override_bg {
            self.bg = override_colors.group.bg;
        }
        if override_colors.override_fg {
            self.fg = override_colors.group.fg;
        }
        if override_colors.override_icon {
            self.icon = override_colors.group.icon;
        }
        self.use_gradient = override_colors.group.use_gradient;
        self.gradient_direction = override_colors.group.gradient_direction;
        self.bg_start = override_colors.group.bg_start;
        self.bg_end = override_colors.group.bg_end;
        self.bg_offset = override_colors.group.bg_offset;
    }
}
