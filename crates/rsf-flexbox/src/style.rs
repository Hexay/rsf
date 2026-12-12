//! The serialized style structs and enums; `Default` is each C# field initializer.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexUnit {
    #[default]
    Pixels,
    Percent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexAlign {
    #[default]
    Start,
    End,
    Center,
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexDirection {
    #[default]
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexJustify {
    #[default]
    Start,
    End,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlexLength {
    pub has_value: bool,
    pub value: f32,
    pub unit: FlexUnit,
}

impl FlexLength {
    /// port: FlexLength.GetValueOrDefault
    pub fn get_value_or_default(&self, default_value: f32) -> f32 {
        if !self.has_value || self.unit != FlexUnit::Pixels {
            return default_value;
        }
        self.value
    }

    /// The `HasValue && Unit == Pixels ? Value : fallback` the measure passes spell out inline.
    pub(crate) fn pixels_or(&self, fallback: f32) -> f32 {
        if self.has_value && self.unit == FlexUnit::Pixels { self.value } else { fallback }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlexValue {
    pub has_value: bool,
    pub value: f32,
}

impl FlexValue {
    /// port: FlexValue.GetOrDefault
    pub fn get_or_default(&self, default_value: f32) -> f32 {
        if !self.has_value {
            return default_value;
        }
        self.value
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlexAlignSelf {
    pub has_value: bool,
    pub value: FlexAlign,
}

impl FlexAlignSelf {
    /// port: FlexAlignSelf.GetValueOrDefault
    pub fn get_value_or_default(&self, default_value: FlexAlign) -> FlexAlign {
        if !self.has_value {
            return default_value;
        }
        self.value
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlexPadding {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

/// The style every `IFlexNode` exposes; each component class declares these fields itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemStyle {
    pub basis: FlexLength,
    pub grow: i32,
    pub shrink: i32,
    pub align_self: FlexAlignSelf,
    pub min_width: FlexLength,
    pub max_width: FlexLength,
    pub min_height: FlexLength,
    pub max_height: FlexLength,
}

impl ItemStyle {
    /// `Shrink = 1` everywhere; `Grow` is 0 on FlexElementBase, 1 on FlexAspectRatio and FlexText.
    pub fn new(grow: i32) -> Self {
        let none = FlexLength::default();
        Self { basis: none, grow, shrink: 1, align_self: FlexAlignSelf::default(), min_width: none, max_width: none, min_height: none, max_height: none }
    }
}
