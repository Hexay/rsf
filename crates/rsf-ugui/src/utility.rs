//! LayoutUtility, and the two Mathf bodies rsf-unity only has in Mono's widened form.

use rsf_unity::mathf;

use crate::graphic::Graphic;
use crate::tree::{CompId, Kind, NodeId, Ui};

/// port: Mathf.Lerp — strict f32 (rsf_unity::mathf::lerp evaluates wide, as the server's Mono does).
pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * mathf::clamp01(t)
}

/// port: Mathf.InverseLerp — strict f32, like [`lerp`].
pub(crate) fn inverse_lerp(a: f32, b: f32, value: f32) -> f32 {
    if a != b { mathf::clamp01((value - a) / (b - a)) } else { 0.0 }
}

/// port: Mathf.Round — `(float)Math.Round((double)f)`: halves go to the even neighbour.
pub(crate) fn round(f: f32) -> f32 {
    f64::from(f).round_ties_even() as f32
}

/// port: SetPropertyUtility.SetStruct — for a float: `float.Equals`, under which NaN equals NaN.
pub(crate) fn set_struct(current_value: &mut f32, new_value: f32) -> bool {
    if *current_value == new_value || (current_value.is_nan() && new_value.is_nan()) {
        return false;
    }
    *current_value = new_value;
    true
}

/// port: Mathf.Log(float,float) — `(float)Math.Log(f, p)`, whose body is `Math.Log(a) / Math.Log(newBase)` past its special cases.
pub(crate) fn log(f: f32, p: f32) -> f32 {
    let (a, new_base) = (f64::from(f), f64::from(p));
    if a.is_nan() {
        return a as f32;
    }
    if new_base.is_nan() {
        return new_base as f32;
    }
    if new_base == 1.0 || (a != 1.0 && (new_base == 0.0 || new_base == f64::INFINITY)) {
        // `double.NaN` is 0.0 / 0.0: x86's negative default NaN.
        return f32::from_bits(0xffc0_0000);
    }
    (a.ln() / new_base.ln()) as f32
}

/// The `ILayoutElement` property a `LayoutUtility.GetLayoutProperty` lambda reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    MinWidth,
    PreferredWidth,
    FlexibleWidth,
    MinHeight,
    PreferredHeight,
    FlexibleHeight,
}

impl Ui {
    /// port: LayoutUtility.GetMinSize
    pub fn get_min_size(&self, rect: NodeId, axis: usize) -> f32 {
        if axis != 0 {
            return self.get_min_height(rect);
        }
        self.get_min_width(rect)
    }

    /// port: LayoutUtility.GetPreferredSize
    pub fn get_preferred_size(&self, rect: NodeId, axis: usize) -> f32 {
        if axis != 0 {
            return self.get_preferred_height(rect);
        }
        self.get_preferred_width(rect)
    }

    /// port: LayoutUtility.GetFlexibleSize
    pub fn get_flexible_size(&self, rect: NodeId, axis: usize) -> f32 {
        if axis != 0 {
            return self.get_flexible_height(rect);
        }
        self.get_flexible_width(rect)
    }

    /// port: LayoutUtility.GetMinWidth
    pub fn get_min_width(&self, rect: NodeId) -> f32 {
        self.get_layout_property(rect, Property::MinWidth, 0.0)
    }

    /// port: LayoutUtility.GetPreferredWidth
    pub fn get_preferred_width(&self, rect: NodeId) -> f32 {
        mathf::max(self.get_layout_property(rect, Property::MinWidth, 0.0), self.get_layout_property(rect, Property::PreferredWidth, 0.0))
    }

    /// port: LayoutUtility.GetFlexibleWidth
    pub fn get_flexible_width(&self, rect: NodeId) -> f32 {
        self.get_layout_property(rect, Property::FlexibleWidth, 0.0)
    }

    /// port: LayoutUtility.GetMinHeight
    pub fn get_min_height(&self, rect: NodeId) -> f32 {
        self.get_layout_property(rect, Property::MinHeight, 0.0)
    }

    /// port: LayoutUtility.GetPreferredHeight
    pub fn get_preferred_height(&self, rect: NodeId) -> f32 {
        mathf::max(self.get_layout_property(rect, Property::MinHeight, 0.0), self.get_layout_property(rect, Property::PreferredHeight, 0.0))
    }

    /// port: LayoutUtility.GetFlexibleHeight
    pub fn get_flexible_height(&self, rect: NodeId) -> f32 {
        self.get_layout_property(rect, Property::FlexibleHeight, 0.0)
    }

    /// port: Image.get_minWidth
    /// port: Image.get_minHeight
    /// port: Image.get_flexibleWidth
    /// port: Image.get_flexibleHeight
    fn image_layout_property(&self, c: CompId, g: &Graphic, property: Property) -> f32 {
        let Some(image) = g.image() else { return -1.0 };
        match property {
            Property::MinWidth | Property::MinHeight => 0.0,
            Property::PreferredWidth => image.preferred_size(0, self.graphic_reference_pixels_per_unit(c)),
            Property::PreferredHeight => image.preferred_size(1, self.graphic_reference_pixels_per_unit(c)),
            Property::FlexibleWidth | Property::FlexibleHeight => -1.0,
        }
    }

    /// port: LayoutUtility.GetLayoutProperty(RectTransform,Func<ILayoutElement,float>,float,ILayoutElement&)
    pub fn get_layout_property(&self, rect: NodeId, property: Property, default_value: f32) -> f32 {
        let mut num = default_value;
        let mut num2 = i32::MIN;
        for layout_element in self.components_where(rect, Kind::is_layout_element) {
            if !self.is_active_and_enabled(layout_element) {
                continue;
            }
            let kind = &self.comp(layout_element).kind;
            let layout_priority = match kind {
                Kind::LayoutElement(e) => e.layout_priority,
                _ => 0,
            };
            if layout_priority < num2 {
                continue;
            }
            let num3 = match kind {
                Kind::LayoutElement(e) => e.property(property),
                Kind::Group(g) => match property {
                    Property::MinWidth => g.total_min_size[0],
                    Property::PreferredWidth => g.total_preferred_size[0],
                    Property::FlexibleWidth => g.total_flexible_size[0],
                    Property::MinHeight => g.total_min_size[1],
                    Property::PreferredHeight => g.total_preferred_size[1],
                    Property::FlexibleHeight => g.total_flexible_size[1],
                },
                Kind::RustControl(_) => self.rust_button_layout_property(layout_element, property),
                Kind::Graphic(g) => self.image_layout_property(layout_element, g, property),
                _ => continue,
            };
            if !(num3 < 0.0) {
                if layout_priority > num2 {
                    num = num3;
                    num2 = layout_priority;
                } else if num3 > num {
                    num = num3;
                }
            }
        }
        num
    }
}
