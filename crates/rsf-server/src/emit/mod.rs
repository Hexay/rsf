//! `rsre emit` over the ECS (research/emit/DESIGN.md § Committed, CORE.md): vanilla bodies in
//! [`generated`](self::emitted) (`tools/emit-gen.sh`, never hand-edited), bound to the world in
//! [`bind`]. Ported code calls an emitted body only through its tagged wrapper in [`live`].
//! `cargo test -p rsf-server --features emit --test emit_vectors` compares them with the hand ports.

#[allow(non_snake_case, non_camel_case_types, unused_variables, clippy::all)]
pub mod traits {
    include!("generated/traits.rs");
}

#[allow(
    non_snake_case,
    unused_mut,
    unused_variables,
    unused_labels,
    unused_assignments,
    unreachable_code,
    unused_parens,
    unused_braces,
    dead_code,
    clippy::all,
    // `Nullable.Value` and friends throw in vanilla: generated code panics there by design
    clippy::expect_used,
    clippy::unwrap_used
)]
pub mod emitted {
    include!("generated/emitted.rs");
}

#[allow(non_camel_case_types)]
mod defaults {
    use super::traits::*;
    include!("generated/defaults.rs");
}

pub mod bind;
pub(crate) mod fields;
#[cfg(feature = "emit")]
pub mod harness;
pub mod live;
