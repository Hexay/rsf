//! Quarries and pump jacks: `ResourceDepositManager`'s per-cell deposits (a deployed extractor's)
//! and the static tables (monument quarries), `MiningQuarry`'s fuel and tick. The server's
//! `deployable/quarry/` owns the entities and children; docs/server/GATHER.md § Quarries.

mod deposit;
pub mod manager_port;
mod process;
pub mod survey;

pub use deposit::{Deposit, DepositEnv, Entry, ITEM, cell_seed, create_from_position, index_from, static_deposit};
pub use process::{QuarryDef, QuarryEnv, fuel_check, process_resources};
