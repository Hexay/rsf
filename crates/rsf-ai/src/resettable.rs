//! `ResettableFloat`: a serialized default and the live value it resets to.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ResettableFloat {
    pub default_value: f32,
    pub value: f32,
}

impl ResettableFloat {
    pub fn new(v: f32) -> Self {
        Self { default_value: v, value: v }
    }

    /// port: ResettableFloat.Reset
    pub fn reset(&mut self) {
        self.value = self.default_value;
    }

    /// port: ResettableFloat.OnAfterDeserialize
    pub fn on_after_deserialize(&mut self) {
        self.value = self.default_value;
    }
}
