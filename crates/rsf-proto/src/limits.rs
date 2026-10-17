/// Decode-time validation, mirroring `BufferStream`'s scopes. Off by default, as in the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limits {
    /// `BeginFieldOperationLimit(n)`: every field read (known or skipped) costs one.
    pub field_ops: Option<u32>,
    /// Reject descending or repeated non-repeated field numbers (`ValidateFieldOrder`).
    pub validate_order: bool,
    /// Reject NaN / ±inf in float and double fields (`ValidateFiniteValue`).
    pub reject_non_finite: bool,
    /// `BeginRepeatedElementLimit(n)`: every repeated element costs one.
    pub repeated_elements: Option<u32>,
}

impl Limits {
    /// No validation: save loads, demos, and any `Proto<T>` read outside a limits scope.
    pub const NONE: Self = Self {
        field_ops: None,
        validate_order: false,
        reject_non_finite: false,
        repeated_elements: None,
    };

    /// `NetRead.UseProtoDeserializationLimits()`: what the server applies to inbound RPC, Tick and Ready.
    pub const fn rpc() -> Self {
        Self {
            field_ops: Some(4096),
            validate_order: true,
            reject_non_finite: true,
            repeated_elements: None,
        }
    }
}
