//! `ResettableFloat`: a serialized default and the live value it resets to.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ResettableFloat {
    /// port: ResettableFloat.get_DefaultValue
    pub default_value: f32,
    /// port: ResettableFloat.get_Value
    /// port: ResettableFloat.set_Value
    pub value: f32,
}

impl ResettableFloat {
    /// port: ResettableFloat..ctor
    pub fn new(v: f32) -> Self {
        Self { default_value: v, value: v }
    }

    /// port: ResettableFloat.OnBeforeSerialize — empty.
    pub fn on_before_serialize(&self) {}

    /// port: ResettableFloat.Reset
    pub fn reset(&mut self) {
        self.value = self.default_value;
    }

    /// port: ResettableFloat.OnAfterDeserialize
    pub fn on_after_deserialize(&mut self) {
        self.value = self.default_value;
    }
}
