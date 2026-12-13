//! LTDescr's callback setters. The original's delegate overloads are told apart by name here.

use crate::descr::LtDescr;

impl<C> LtDescr<C> {
    /// port: LTDescr.setOnComplete(Action)
    pub fn set_on_complete(&mut self, on_complete: C) -> &mut Self {
        self.optional.on_complete = Some(on_complete);
        self.has_extra_on_completes = true;
        self
    }

    /// port: LTDescr.setOnComplete(Action<object>)
    /// port: LTDescr.setOnComplete(Action<object>,object)
    pub fn set_on_complete_object(&mut self, on_complete: C, on_complete_param: Option<C>) -> &mut Self {
        self.optional.on_complete_object = Some(on_complete);
        self.has_extra_on_completes = true;
        if on_complete_param.is_some() {
            self.optional.on_complete_param = on_complete_param;
        }
        self
    }

    /// port: LTDescr.setOnCompleteParam
    pub fn set_on_complete_param(&mut self, on_complete_param: Option<C>) -> &mut Self {
        self.optional.on_complete_param = on_complete_param;
        self.has_extra_on_completes = true;
        self
    }

    /// port: LTDescr.setOnUpdate(Action<float>)
    pub fn set_on_update(&mut self, on_update: C) -> &mut Self {
        self.optional.on_update_float = Some(on_update);
        self.has_update_callback = true;
        self
    }

    /// port: LTDescr.setOnUpdateRatio
    pub fn set_on_update_ratio(&mut self, on_update: C) -> &mut Self {
        self.optional.on_update_float_ratio = Some(on_update);
        self.has_update_callback = true;
        self
    }

    /// port: LTDescr.setOnUpdateObject
    /// port: LTDescr.setOnUpdate(Action<float,object>,object)
    pub fn set_on_update_object(&mut self, on_update: C, on_update_param: Option<C>) -> &mut Self {
        self.optional.on_update_float_object = Some(on_update);
        self.has_update_callback = true;
        if on_update_param.is_some() {
            self.optional.on_update_param = on_update_param;
        }
        self
    }

    /// port: LTDescr.setOnUpdate(Action<Vector3,object>,object)
    pub fn set_on_update_vector3_object(&mut self, on_update: C, on_update_param: Option<C>) -> &mut Self {
        self.optional.on_update_vector3_object = Some(on_update);
        self.has_update_callback = true;
        if on_update_param.is_some() {
            self.optional.on_update_param = on_update_param;
        }
        self
    }

    /// port: LTDescr.setOnUpdateVector2
    /// port: LTDescr.setOnUpdate(Action<Vector2>,object)
    pub fn set_on_update_vector2(&mut self, on_update: C, on_update_param: Option<C>) -> &mut Self {
        self.optional.on_update_vector2 = Some(on_update);
        self.has_update_callback = true;
        if on_update_param.is_some() {
            self.optional.on_update_param = on_update_param;
        }
        self
    }

    /// port: LTDescr.setOnUpdateVector3
    /// port: LTDescr.setOnUpdate(Action<Vector3>,object)
    pub fn set_on_update_vector3(&mut self, on_update: C, on_update_param: Option<C>) -> &mut Self {
        self.optional.on_update_vector3 = Some(on_update);
        self.has_update_callback = true;
        if on_update_param.is_some() {
            self.optional.on_update_param = on_update_param;
        }
        self
    }

    /// port: LTDescr.setOnUpdateColor(Action<Color>)
    /// port: LTDescr.setOnUpdate(Action<Color>)
    pub fn set_on_update_color(&mut self, on_update: C) -> &mut Self {
        self.optional.on_update_color = Some(on_update);
        self.has_update_callback = true;
        self
    }

    /// port: LTDescr.setOnUpdateColor(Action<Color,object>)
    /// port: LTDescr.setOnUpdate(Action<Color,object>)
    pub fn set_on_update_color_object(&mut self, on_update: C) -> &mut Self {
        self.optional.on_update_color_object = Some(on_update);
        self.has_update_callback = true;
        self
    }

    /// port: LTDescr.setOnUpdateParam
    pub fn set_on_update_param(&mut self, on_update_param: Option<C>) -> &mut Self {
        self.optional.on_update_param = on_update_param;
        self
    }

    /// port: LTDescr.setOnStart
    pub fn set_on_start(&mut self, on_start: C) -> &mut Self {
        self.optional.on_start = Some(on_start);
        self
    }
}
