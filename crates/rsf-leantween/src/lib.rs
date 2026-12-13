//! LeanTween as Facepunch.UnityEngine.dll ships it: the descr pool, the managed update loop and the easing
//! table, ported statement by statement and checked bit for bit against the install's DLL (`tools/uioracle`,
//! docs/client/UI-PORT.md). Float math is plain f32. What it tweens lives in the host ([`Host`]).
//!
//! Not ported: sequences (LTSeq), LTRect / GUI tweens, paths and splines, world-space move and every rotate,
//! the Renderer / SpriteRenderer / Text colour paths, `destroyOnComplete`, events.

// `!(a < b)` is the C# as written and differs from `a >= b` on NaN.
#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod cancel;
mod descr;
mod descr_callbacks;
mod descr_ease;
mod descr_set;
pub mod ease;
pub mod ease_bounce;
mod host;
mod tween;
mod types;
mod update;

pub use cancel::{cancel, cancel_all, cancel_object};
pub use descr::{Color, Curve, Ease, LtDescr, Optional, TweenAction, Vec3, lean_tween_type};
pub use tween::LeanTween;
pub use update::{Arg, Host, Property, Time, set_from, update};
