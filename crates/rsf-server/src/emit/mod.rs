//! `rsre emit` over the ECS (research/emit/CORE.md): the core vector sets' vanilla bodies, generated
//! into out/emit/rsf-server-vectors (untracked until the user approves committing generated code) by
//! `tools/emit-vectors.sh`, bound to the world in [`bind`].
//! `cargo test -p rsf-server --features emit --test emit_vectors` compares them with the hand ports.

#[allow(non_snake_case, non_camel_case_types, unused_variables, clippy::all)]
pub mod traits {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/emit/rsf-server-vectors/traits.rs"));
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
    clippy::all
)]
pub mod emitted {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/emit/rsf-server-vectors/emitted.rs"));
}

#[allow(non_camel_case_types)]
mod defaults {
    use super::traits::*;
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/emit/rsf-server-vectors/defaults.rs"));
}

pub mod bind;
pub mod harness;
