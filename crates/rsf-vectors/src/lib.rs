//! Trace-oracle vectors (research/porting-plan.md § T3, docs/net/PROBES.md § Vectors).
//!
//! A vanilla vector probe records a call's read set at entry (`pre`: the reached object graph's
//! fields, statics, clocks, Random state) and its write set at exit (`post`). [`extract`] turns a
//! run's probe.jsonl into `data/vectors/<Type.Method>.jsonl` (with each call's direct probed callees);
//! [`check`] runs a port against those files: build the state from `pre`, call, compare against
//! `post` bit for bit (floats travel as their bits).

pub mod arg_names;
pub mod around;
pub mod board;
pub mod born;
pub mod check;
pub mod cli;
pub mod client_info;
pub mod cover;
pub mod cs_format;
pub mod cs_parse;
pub mod evidence;
pub mod extract;
pub mod format;
pub mod killed;
pub mod lost;
pub mod oracle;
pub mod paired;
pub mod proto;
pub mod reads;
pub mod reason;
pub mod run;
pub mod save;
pub mod step;
pub mod tamper;
pub mod tier;

pub use check::{Outcome, Report, Trace};
pub use format::{Call, Node, Snap, Vector};
