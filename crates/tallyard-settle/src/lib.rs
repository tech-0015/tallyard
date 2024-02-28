//! Settlement instructions and the batches they are settled in.
//!
//! Instructions carry signed amounts so that a batch can report both
//! directions. Totals are gross; how much actually moves between each pair of
//! parties is a separate question this crate does not answer.

pub mod instruction;
pub mod settle_batch;

pub use instruction::{Instruction, InstructionBook, InstructionState};
pub use settle_batch::SettlementBatch;
