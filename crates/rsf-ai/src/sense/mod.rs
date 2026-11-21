//! The rest of `SenseComponent` beyond the wired sight tick (vision/) and targeting (senses.rs):
//! memory queries, hearing / food / fire detection, allies, traces, target locks.
//! Not ported: `Observer` / `Agent` (cached `GetComponent` lookups: the host's).

pub mod allies;
pub mod claw_marks;
pub mod detect;
pub mod growl;
pub mod lock;
pub mod query;
pub mod zone;
