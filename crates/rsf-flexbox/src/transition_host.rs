//! What LeanTween reaches of a flex tree for FlexTransition: scales, the clock and the transition delegates.

use rsf_leantween::{Arg, Host, LeanTween, Property, Time, Vec3};

use crate::transition::{TransitionCallback, Transitions};

impl Host for Transitions {
    type Callback = TransitionCallback;

    fn lean_tween(&mut self) -> &mut LeanTween<TransitionCallback> {
        &mut self.lean_tween
    }

    // Nothing here destroys an object.
    fn exists(&self, _trans: usize) -> bool {
        true
    }

    fn time(&self) -> Time {
        self.time
    }

    fn get(&mut self, trans: usize, property: Property) -> Vec3 {
        match property {
            Property::LocalScale => self.local_scale(trans),
            other => panic!("FlexTransition tweens no {other:?}"),
        }
    }

    fn set(&mut self, trans: usize, property: Property, value: Vec3) {
        match property {
            Property::LocalScale => self.set_local_scale(trans, value),
            other => panic!("FlexTransition tweens no {other:?}"),
        }
    }

    fn call(&mut self, callback: TransitionCallback, arg: Arg<TransitionCallback>) {
        match (callback, arg) {
            (TransitionCallback::LayoutDirty, Arg::FloatObject(_, TransitionCallback::Element(element)) | Arg::Vector3Object(_, TransitionCallback::Element(element))) => {
                self.tree.set_layout_dirty(element, false);
            }
            (TransitionCallback::Property(element, property), Arg::FloatObject(new_value, _)) => {
                if let Some(value) = self.property(element, property) {
                    *value = new_value;
                }
                self.tree.set_layout_dirty(element, false);
            }
            (TransitionCallback::TextColor, Arg::ColorObject(value, Some(TransitionCallback::Text(text)))) => self.set_text_color(text, value),
            (callback, arg) => panic!("{callback:?} called with {arg:?}"),
        }
    }
}
